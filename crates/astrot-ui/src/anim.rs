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

//! Value animations with the timing of TStar's `QVariantAnimation` / `QPropertyAnimation`:
//! a start value, an end value, a duration and an easing curve, restarted from the current
//! value whenever the end value changes (`stop(); setStartValue(current); setEndValue(..);
//! start();`).

/// `QEasingCurve::OutQuad`.
pub fn out_quad(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

/// `QEasingCurve::InQuad`.
pub fn in_quad(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t
}

/// `QEasingCurve::InOutQuad`.
pub fn in_out_quad(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 2.0 * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(2) / 2.0 }
}

/// One animated value.
#[derive(Debug, Clone, Copy)]
pub struct Tween {
    from: f32,
    to: f32,
    start: f64,
    duration: f64,
    ease: fn(f64) -> f64,
}

impl Tween {
    /// A value at rest at `value`, animated over `duration` seconds with `ease`.
    pub fn new(value: f32, duration: f64, ease: fn(f64) -> f64) -> Self {
        Self { from: value, to: value, start: f64::NEG_INFINITY, duration, ease }
    }

    /// The value at `now`.
    pub fn value(&self, now: f64) -> f32 {
        if self.duration <= 0.0 || now >= self.start + self.duration {
            return self.to;
        }
        let k = (self.ease)((now - self.start) / self.duration) as f32;
        self.from + (self.to - self.from) * k
    }

    /// The end value the animation runs towards.
    pub fn target(&self) -> f32 {
        self.to
    }

    /// True while the value is still moving.
    pub fn running(&self, now: f64) -> bool {
        now < self.start + self.duration && self.from != self.to
    }

    /// Animates from the current value to `to` (nothing happens when `to` is already the end
    /// value, so calling it every frame with the same target keeps the running animation).
    pub fn animate_to(&mut self, to: f32, now: f64) {
        if to == self.to {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = now;
    }

    /// Jumps to `value` without animating (a drag of the resize handle).
    pub fn set(&mut self, value: f32) {
        self.from = value;
        self.to = value;
        self.start = f64::NEG_INFINITY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_quad_matches_qt() {
        assert_eq!(out_quad(0.0), 0.0);
        assert_eq!(out_quad(0.5), 0.75);
        assert_eq!(out_quad(1.0), 1.0);
        assert_eq!(in_quad(0.5), 0.25);
        assert_eq!(in_out_quad(0.25), 0.125);
        assert_eq!(in_out_quad(0.75), 0.875);
    }

    #[test]
    fn a_retarget_starts_from_the_current_value() {
        let mut t = Tween::new(0.0, 0.25, out_quad);
        t.animate_to(350.0, 1.0);
        assert_eq!(t.value(1.0), 0.0);
        assert!((t.value(1.125) - 262.5).abs() < 1e-3);
        assert!(t.running(1.2));
        t.animate_to(0.0, 1.125);
        assert!((t.value(1.125) - 262.5).abs() < 1e-3);
        assert_eq!(t.value(1.5), 0.0);
        assert!(!t.running(1.5));
        t.set(120.0);
        assert_eq!(t.value(0.0), 120.0);
    }
}
