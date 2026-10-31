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

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2};

const SPLASH_W: f32 = 500.0;
const SPLASH_H: f32 = 320.0;
const FADE_IN_DUR: f32 = 0.8;
const FADE_OUT_DUR: f32 = 0.8;
const MAIN_FADE_DUR: f32 = 0.25;

/// One staged progress entry as in `TStar/src/main.cpp::splashStep`.
#[derive(Debug, Clone)]
struct Step {
    message: &'static str,
    progress: f32,
    wait: f32,
}

const STEPS: &[Step] = &[
    Step { message: "Initializing Core Systems...", progress: 10.0, wait: 0.10 },
    Step { message: "Loading Configuration...", progress: 15.0, wait: 0.10 },
    Step { message: "Initializing Memory Manager...", progress: 20.0, wait: 0.10 },
    Step { message: "Loading Image Processing Algorithms...", progress: 30.0, wait: 0.10 },
    Step { message: "Initializing OpenCV Backend...", progress: 35.0, wait: 0.10 },
    Step { message: "Loading Color Management...", progress: 40.0, wait: 0.10 },
    Step { message: "Setting up Dark Theme...", progress: 50.0, wait: 0.10 },
    Step { message: "Configuring UI Colors...", progress: 55.0, wait: 0.10 },
    Step { message: "Loading Stylesheets...", progress: 60.0, wait: 0.10 },
    Step { message: "Applying Custom Widgets...", progress: 65.0, wait: 0.10 },
    Step { message: "Loading Icons & Resources...", progress: 70.0, wait: 0.10 },
    Step { message: "Initializing Tool Dialogs...", progress: 75.0, wait: 0.10 },
    Step { message: "Constructing Main Window...", progress: 80.0, wait: 0.10 },
    Step { message: "Configuring Workspace...", progress: 90.0, wait: 0.10 },
    Step { message: "Finalizing Setup...", progress: 95.0, wait: 0.10 },
    Step { message: "Ready!", progress: 100.0, wait: 0.15 },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    FadeIn,
    Steps,
    FadeOut,
    MainFadeIn,
    Done,
}

/// Easing helpers matching `QEasingCurve::OutQuad` and `InQuad`.
fn ease_out_quad(t: f32) -> f32 {
    1.0 - (1.0 - t) * (1.0 - t)
}
#[allow(dead_code)]
fn ease_in_quad(t: f32) -> f32 {
    t * t
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8,
    )
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    let alpha = (c.a() as f32 * a.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_premultiplied(c.r(), c.g(), c.b(), alpha)
}

/// Draw a vertical gradient by slicing the rect into `n` horizontal strips.
fn paint_vertical_gradient(p: &egui::Painter, rect: Rect, stops: &[(f32, Color32)], alpha: f32, n: usize) {
    if stops.is_empty() || n == 0 {
        return;
    }
    let n = n.max(2);
    let h = rect.height() / n as f32;
    for i in 0..n {
        let y0 = rect.min.y + i as f32 * h;
        let y1 = y0 + h + 0.5;
        let t = (i as f32 + 0.5) / n as f32;
        // find segment
        let mut col = stops[0].1;
        for w in stops.windows(2) {
            let (t0, c0) = w[0];
            let (t1, c1) = w[1];
            if t >= t0 && t <= t1 {
                let local = if (t1 - t0).abs() < 1e-6 { 0.0 } else { (t - t0) / (t1 - t0) };
                col = lerp_color(c0, c1, local);
                break;
            }
            if t > t1 {
                col = c1;
            }
        }
        let r = Rect::from_min_max(Pos2::new(rect.min.x, y0), Pos2::new(rect.max.x, y1));
        p.rect_filled(r, CornerRadius::ZERO, with_alpha(col, alpha));
    }
}

fn paint_horizontal_gradient(p: &egui::Painter, rect: Rect, stops: &[(f32, Color32)], alpha: f32, n: usize) {
    if stops.is_empty() || n == 0 {
        return;
    }
    let n = n.max(2);
    let w = rect.width() / n as f32;
    for i in 0..n {
        let x0 = rect.min.x + i as f32 * w;
        let x1 = x0 + w + 0.5;
        let t = (i as f32 + 0.5) / n as f32;
        let mut col = stops[0].1;
        for win in stops.windows(2) {
            let (t0, c0) = win[0];
            let (t1, c1) = win[1];
            if t >= t0 && t <= t1 {
                let local = if (t1 - t0).abs() < 1e-6 { 0.0 } else { (t - t0) / (t1 - t0) };
                col = lerp_color(c0, c1, local);
                break;
            }
            if t > t1 {
                col = c1;
            }
        }
        let r = Rect::from_min_max(Pos2::new(x0, rect.min.y), Pos2::new(x1, rect.max.y));
        p.rect_filled(r, CornerRadius::ZERO, with_alpha(col, alpha));
    }
}

/// The splash overlay state. Mirrors `SplashScreen` in TStar.
pub struct Splash {
    phase: Phase,
    phase_start: f64,
    step_idx: usize,
    step_start: f64,
    displayed: f32,
    target: f32,
    message: String,
    opacity: f32,
    // fade animation bookkeeping
    fade_from: f32,
    fade_to: f32,
    fade_dur: f32,
    fade_start: f64,
    fade_curve: fn(f32) -> f32,
    // textures
    logo: Option<egui::TextureHandle>,
    bg: Option<egui::TextureHandle>,
    #[allow(dead_code)]
    started: bool,
}

impl std::fmt::Debug for Splash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Splash")
            .field("phase", &self.phase)
            .field("displayed", &self.displayed)
            .field("target", &self.target)
            .field("message", &self.message)
            .field("opacity", &self.opacity)
            .finish()
    }
}

impl Splash {
    pub fn new(now: f64) -> Self {
        Self {
            phase: Phase::FadeIn,
            phase_start: now,
            step_idx: 0,
            step_start: now + FADE_IN_DUR as f64 * 0.6,
            displayed: 0.0,
            target: 0.0,
            message: "Starting...".to_string(),
            opacity: 0.0,
            fade_from: 0.0,
            fade_to: 1.0,
            fade_dur: FADE_IN_DUR,
            fade_start: now,
            fade_curve: ease_out_quad,
            logo: None,
            bg: None,
            started: true,
        }
    }

    /// Whether the splash should still be drawn (including main fade).
    pub fn active(&self) -> bool {
        self.phase != Phase::Done
    }

    /// Whether the main window should be drawn behind the splash (after fade-out).
    pub fn main_opacity(&self) -> f32 {
        match self.phase {
            Phase::MainFadeIn => self.opacity,
            Phase::Done => 1.0,
            _ => 0.0,
        }
    }

    /// Splash opacity (0..1) for the overlay itself.
    pub fn splash_opacity(&self) -> f32 {
        match self.phase {
            Phase::FadeIn | Phase::Steps => self.opacity,
            Phase::FadeOut => self.opacity,
            _ => 0.0,
        }
    }

    pub fn is_done(&self) -> bool {
        self.phase == Phase::Done
    }

    fn set_fade(&mut self, from: f32, to: f32, dur: f32, curve: fn(f32) -> f32, now: f64) {
        self.fade_from = from;
        self.fade_to = to;
        self.fade_dur = dur;
        self.fade_start = now;
        self.fade_curve = curve;
    }

    /// Called each frame. Returns true if a repaint is needed.
    pub fn update(&mut self, now: f64) -> bool {
        // exponential smoothing of progress as in SplashScreen::updateSmoothProgress
        // TStar uses 0.2 per 16 ms tick; we apply same per frame (approx 60 fps)
        if (self.displayed - self.target).abs() < 0.1 {
            self.displayed = self.target;
        } else {
            self.displayed += (self.target - self.displayed) * 0.2;
        }

        // fade interpolation
        let fade_t = ((now - self.fade_start) as f32 / self.fade_dur).clamp(0.0, 1.0);
        let k = (self.fade_curve)(fade_t);
        self.opacity = self.fade_from + (self.fade_to - self.fade_from) * k;

        match self.phase {
            Phase::FadeIn => {
                if now - self.phase_start >= FADE_IN_DUR as f64 {
                    self.phase = Phase::Steps;
                    self.phase_start = now;
                    self.step_idx = 0;
                    self.step_start = now;
                    if let Some(s) = STEPS.first() {
                        self.target = s.progress;
                        self.message = s.message.to_string();
                    }
                    self.set_fade(1.0, 1.0, 1.0, ease_out_quad, now);
                    self.opacity = 1.0;
                }
            }
            Phase::Steps => {
                if self.step_idx < STEPS.len() {
                    let step = &STEPS[self.step_idx];
                    if now - self.step_start >= step.wait as f64 {
                        self.step_idx += 1;
                        if self.step_idx < STEPS.len() {
                            let next = &STEPS[self.step_idx];
                            self.target = next.progress;
                            self.message = next.message.to_string();
                            self.step_start = now;
                        } else {
                            // all steps done, start fade out
                            self.phase = Phase::FadeOut;
                            self.phase_start = now;
                            self.set_fade(1.0, 0.0, FADE_OUT_DUR, ease_out_quad, now);
                        }
                    }
                }
            }
            Phase::FadeOut => {
                if now - self.phase_start >= FADE_OUT_DUR as f64 {
                    self.phase = Phase::MainFadeIn;
                    self.phase_start = now;
                    self.set_fade(0.0, 1.0, MAIN_FADE_DUR, ease_out_quad, now);
                    self.opacity = 0.0;
                }
            }
            Phase::MainFadeIn => {
                if now - self.phase_start >= MAIN_FADE_DUR as f64 {
                    self.phase = Phase::Done;
                    self.opacity = 1.0;
                }
            }
            Phase::Done => {}
        }
        true
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.logo.is_none() {
            if let Some(img) = crate::assets::decode_png(crate::assets::LOGO_PNG) {
                let tex = ctx.load_texture("splash_logo", img, egui::TextureOptions::LINEAR);
                self.logo = Some(tex);
            }
        }
        if self.bg.is_none() {
            if let Some(img) = crate::assets::decode_png(crate::assets::BACKGROUND_PNG) {
                let tex = ctx.load_texture("splash_bg", img, egui::TextureOptions::LINEAR);
                self.bg = Some(tex);
            }
        }
    }

    /// Paint the splash centred in `viewport`. Returns the rect of the splash card.
    pub fn paint(&mut self, ui: &mut egui::Ui) -> Option<Rect> {
        let viewport = ui.max_rect();
        // background dim behind splash
        let dim_alpha = self.splash_opacity() * 0.65;
        if dim_alpha > 0.01 {
            ui.painter().rect_filled(viewport, CornerRadius::ZERO, Color32::from_rgba_premultiplied(0, 0, 0, (dim_alpha * 255.0) as u8));
        }
        if matches!(self.phase, Phase::MainFadeIn | Phase::Done) && self.splash_opacity() < 0.01 {
            return None;
        }
        let alpha = self.splash_opacity();
        if alpha < 0.01 {
            return None;
        }
        self.ensure_textures(ui.ctx());
        let splash_rect = Rect::from_center_size(viewport.center(), Vec2::new(SPLASH_W, SPLASH_H));
        // clip to viewport
        ui.painter().rect_filled(splash_rect, CornerRadius::same(4), with_alpha(Color32::from_rgb(15, 15, 25), alpha));
        // Use a dedicated painter for the splash card so we can control alpha precisely
        let p = ui.painter_at(splash_rect);

        // base gradient (deep-space)
        paint_vertical_gradient(
            &p,
            splash_rect,
            &[(0.0, Color32::from_rgb(15, 15, 25)), (0.5, Color32::from_rgb(25, 25, 45)), (1.0, Color32::from_rgb(10, 10, 20))],
            alpha,
            64,
        );

        // optional background image at 35% opacity
        if let Some(bg) = &self.bg {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            // draw with alpha 0.35 * splash alpha
            let bg_alpha = (0.35 * alpha * 255.0) as u8;
            p.image(bg.id(), splash_rect, uv, Color32::from_rgba_premultiplied(255, 255, 255, bg_alpha));
            // fade overlay: transparent at mid-height, opaque at bottom
            let half = Rect::from_min_max(Pos2::new(splash_rect.min.x, splash_rect.min.y + SPLASH_H * 0.5), splash_rect.max);
            paint_vertical_gradient(
                &p,
                half,
                &[
                    (0.0, Color32::from_rgba_premultiplied(15, 15, 25, 0)),
                    (0.7, Color32::from_rgba_premultiplied(15, 15, 25, 200)),
                    (1.0, Color32::from_rgba_premultiplied(10, 10, 20, 255)),
                ],
                alpha,
                32,
            );
        }

        // border
        p.rect_stroke(
            splash_rect,
            CornerRadius::same(4),
            Stroke::new(1.0, with_alpha(Color32::from_rgb(60, 60, 80), alpha)),
            egui::StrokeKind::Middle,
        );

        // logo centred at y=40 (relative to splash)
        if let Some(logo) = &self.logo {
            let logo_size = Vec2::new(120.0, 120.0);
            let logo_pos = Pos2::new(splash_rect.center().x - 60.0, splash_rect.min.y + 40.0);
            let logo_rect = Rect::from_min_size(logo_pos, logo_size);
            p.image(logo.id(), logo_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), with_alpha(Color32::WHITE, alpha));
        } else {
            // fallback vector logo placeholder
            let r = Rect::from_center_size(Pos2::new(splash_rect.center().x, splash_rect.min.y + 100.0), Vec2::splat(60.0));
            p.circle_filled(r.center(), 30.0, with_alpha(Color32::from_rgb(80, 140, 220), alpha));
            p.text(r.center(), Align2::CENTER_CENTER, "*", FontId::proportional(36.0), with_alpha(Color32::WHITE, alpha));
        }

        // title
        let version = env!("CARGO_PKG_VERSION");
        p.text(
            Pos2::new(splash_rect.center().x, splash_rect.min.y + 170.0 + 17.0),
            Align2::CENTER_CENTER,
            format!("AstroT v{version}"),
            FontId::new(24.0, egui::FontFamily::Proportional),
            with_alpha(Color32::WHITE, alpha),
        );
        // subtitle
        p.text(
            Pos2::new(splash_rect.center().x, splash_rect.min.y + 205.0 + 15.0),
            Align2::CENTER_CENTER,
            "Professional astro editing app",
            FontId::new(16.0, egui::FontFamily::Proportional),
            with_alpha(Color32::from_rgb(180, 180, 200), alpha),
        );

        // progress bar
        let bar_margin = 50.0;
        let bar_y = splash_rect.max.y - 60.0;
        let bar_w = SPLASH_W - bar_margin * 2.0;
        let bar_h = 4.0;
        let track_rect = Rect::from_min_size(Pos2::new(splash_rect.min.x + bar_margin, bar_y), Vec2::new(bar_w, bar_h));
        p.rect_filled(track_rect, CornerRadius::same(2), with_alpha(Color32::from_rgb(40, 40, 60), alpha));
        if self.displayed > 0.1 {
            let fill_w = (bar_w * self.displayed / 100.0).clamp(0.0, bar_w);
            let fill_rect = Rect::from_min_size(Pos2::new(splash_rect.min.x + bar_margin, bar_y), Vec2::new(fill_w, bar_h));
            // gradient fill: 80,140,220 -> 140,180,255
            paint_horizontal_gradient(
                &p,
                fill_rect,
                &[(0.0, Color32::from_rgb(80, 140, 220)), (1.0, Color32::from_rgb(140, 180, 255))],
                alpha,
                32,
            );
            // rounded cap for fill (overlay rounded rect)
            // we already painted gradient as rect; add rounded clipping via overlay stroke not needed for fidelity
        }

        // loading message
        p.text(
            Pos2::new(splash_rect.min.x + bar_margin, bar_y + 10.0 + 6.0),
            Align2::LEFT_CENTER,
            &self.message,
            FontId::new(11.0, egui::FontFamily::Proportional),
            with_alpha(Color32::from_rgb(150, 150, 180), alpha),
        );

        // copyright
        p.text(
            Pos2::new(splash_rect.center().x, splash_rect.max.y - 15.0),
            Align2::CENTER_CENTER,
            "(c) 2026 Fabio Tempera",
            FontId::new(10.0, egui::FontFamily::Proportional),
            with_alpha(Color32::from_rgb(100, 100, 130), alpha),
        );

        Some(splash_rect)
    }
}
