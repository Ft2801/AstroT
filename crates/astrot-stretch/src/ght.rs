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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use astrot_stats::platform::{expf, logf, powf};
use astrot_stats::robust::{roundf_to_word, word_of};
use serde::{Deserialize, Serialize};

use crate::{ChannelMask, ClipMode, rgbblend};

/// Transform family (the engine `STRETCH_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StretchType {
    #[default]
    PayneNormal,
    PayneInverse,
    Asinh,
    InvAsinh,
    Linear,
}

/// Colour handling (the engine `COL_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColourModel {
    /// Each channel stretched independently (the engine CLI default).
    #[default]
    Independent,
    /// Stretch Rec.709 luminance and scale channels (the reference "WeightedLum").
    HumanLuminance,
    /// Stretch the even-weighted luminance.
    EvenLuminance,
    /// Stretch the HSL saturation plane (the engine GHT `-sat`; the reference GHS uses its separate implementation).
    Saturation,
}

/// Parameters of a GHS/GHT transformation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GhtParams {
    /// Internal stretch factor D ≥ 0 (0 = identity).
    pub d: f32,
    /// Local intensity B (the engine CLI: 0..15, GUI: -5..15).
    pub b: f32,
    /// Symmetry point.
    pub sp: f32,
    /// Shadow protection point (≤ SP).
    pub lp: f32,
    /// Highlight protection point (≥ SP).
    pub hp: f32,
    /// Black point (linear stretch only).
    pub bp: f32,
    pub stretch: StretchType,
    pub colour: ColourModel,
    pub clip: ClipMode,
    pub channels: ChannelMask,
}

impl Default for GhtParams {
    fn default() -> Self {
        Self {
            d: 0.0,
            b: 0.0,
            sp: 0.0,
            lp: 0.0,
            hp: 1.0,
            bp: 0.0,
            stretch: StretchType::PayneNormal,
            colour: ColourModel::Independent,
            clip: ClipMode::RgbBlend,
            channels: ChannelMask::default(),
        }
    }
}

impl GhtParams {
    /// The engine CLI semantics: `-D=x` means `D = expm1(x)`; `|B| < 1e-3` snaps to 0.
    pub fn from_plan_cli_d(mut self, d_cli: f64) -> Self {
        self.d = d_cli.exp_m1() as f32;
        if self.b.abs() < 1e-3 {
            self.b = 0.0;
        }
        self
    }

    /// Range checks (same messages as the engine where applicable).
    pub fn validate(&self) -> Result<()> {
        let fin = [self.d, self.b, self.sp, self.lp, self.hp, self.bp].iter().all(|v| v.is_finite());
        if !fin {
            return Err(Error::param("ght", "parameters must be finite"));
        }
        if self.stretch == StretchType::Linear {
            if !(0.0..1.0).contains(&self.bp) {
                return Err(Error::param("BP", "must be >= 0.0 and < 1.0"));
            }
            return Ok(());
        }
        if self.d < 0.0 {
            return Err(Error::param("D", "must be >= 0"));
        }
        if !(-5.0..=15.0).contains(&self.b) {
            return Err(Error::param("B", "must be in [-5, 15]"));
        }
        if !(0.0..=1.0).contains(&self.sp) {
            return Err(Error::param("SP", "must be >= 0.0 and <= 1.0"));
        }
        if self.lp < 0.0 || self.lp > self.sp {
            return Err(Error::param("LP", "must be >= 0.0 and <= SP"));
        }
        if self.hp < self.sp || self.hp > 1.0 {
            return Err(Error::param("HP", "must be >= SP and <= 1.0"));
        }
        Ok(())
    }
}

/// Precomputed coefficients (the engine `ght_compute_params`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[allow(missing_docs)]
pub struct Coeffs {
    pub qlp: f32,
    pub q0: f32,
    pub qwp: f32,
    pub q1: f32,
    pub q: f32,
    pub a1: f32,
    pub b1: f32,
    pub a2: f32,
    pub b2: f32,
    pub c2: f32,
    pub d2: f32,
    pub e2: f32,
    pub a3: f32,
    pub b3: f32,
    pub c3: f32,
    pub d3: f32,
    pub e3: f32,
    pub a4: f32,
    pub b4: f32,
    pub lpt: f32,
    pub spt: f32,
    pub hpt: f32,
}

#[inline]
fn pw(a: f32, b: f32) -> f64 {
    f64::from(a).powf(f64::from(b))
}
#[inline]
fn ex(a: f32) -> f64 {
    f64::from(a).exp()
}

/// The engine `GHTsetup`. Transcendentals are evaluated in `f64` (C promotes to double), the rest
/// in `f32`, so results match the engine to ~1 ulp.
#[allow(clippy::many_single_char_names)]
pub fn setup(b_in: f32, d: f32, lp: f32, sp: f32, hp: f32, st: StretchType) -> Coeffs {
    let mut c = Coeffs::default();
    if d == 0.0 || st == StretchType::Linear {
        return c;
    }
    let (fd, fhp) = (f64::from(d), f64::from(hp));
    match st {
        StretchType::PayneNormal | StretchType::PayneInverse => {
            let mut b = b_in;
            if b == -1.0 {
                c.qlp = (-(f64::from(d * (sp - lp))).ln_1p()) as f32;
                c.q0 = c.qlp - d * lp / (1.0 + d * (sp - lp));
                c.qwp = f64::from(d * (hp - sp)).ln_1p() as f32;
                c.q1 = c.qwp + d * (1.0 - hp) / (1.0 + d * (hp - sp));
                c.q = 1.0 / (c.q1 - c.q0);
                if st == StretchType::PayneNormal {
                    c.b1 = (1.0 + d * (sp - lp)) / (d * c.q);
                    c.a2 = (-c.q0) * c.q;
                    c.b2 = -c.q;
                    c.c2 = 1.0 + d * sp;
                    c.d2 = -d;
                    c.a3 = (-c.q0) * c.q;
                    c.b3 = c.q;
                    c.c3 = 1.0 - d * sp;
                    c.d3 = d;
                    c.a4 = (c.qwp - c.q0 - d * hp / (1.0 + d * (hp - sp))) * c.q;
                    c.b4 = c.q * d / (1.0 + d * (hp - sp));
                } else {
                    c.lpt = (c.qlp - c.q0) * c.q;
                    c.spt = c.q0 * c.q; // GHT-001: verbatim
                    c.hpt = (c.qwp - c.q0) * c.q;
                    c.b1 = (1.0 + d * (sp - lp)) / (d * c.q);
                    c.a2 = (1.0 + d * sp) / d;
                    c.b2 = -1.0 / d;
                    c.c2 = -c.q0;
                    c.d2 = -1.0 / c.q;
                    c.a3 = -(1.0 - d * sp) / d;
                    c.b3 = 1.0 / d;
                    c.c3 = c.q0;
                    c.d3 = 1.0 / c.q;
                    c.a4 = hp + (c.q0 - c.qwp) * (1.0 + d * (hp - sp)) / d;
                    c.b4 = (1.0 + d * (hp - sp)) / (c.q * d);
                }
            } else if b < 0.0 {
                b = -b;
                let fb = f64::from(b);
                let base_s = 1.0 + d * b * (sp - lp);
                let base_h = 1.0 + d * b * (hp - sp);
                c.qlp = ((1.0 - pw(base_s, (b - 1.0) / b)) / f64::from(b - 1.0)) as f32;
                c.q0 = (f64::from(c.qlp) - f64::from(d * lp) * pw(base_s, -1.0 / b)) as f32;
                c.qwp = ((pw(base_h, (b - 1.0) / b) - 1.0) / f64::from(b - 1.0)) as f32;
                c.q1 = (f64::from(c.qwp) + f64::from(d * (1.0 - hp)) * pw(base_h, -1.0 / b)) as f32;
                c.q = 1.0 / (c.q1 - c.q0);
                c.lpt = (c.qlp - c.q0) * c.q;
                c.spt = -c.q0 * c.q;
                c.hpt = (c.qwp - c.q0) * c.q;
                if st == StretchType::PayneNormal {
                    c.b1 = (fd * pw(base_s, -1.0 / b) * f64::from(c.q)) as f32;
                    c.a2 = (1.0 / (b - 1.0) - c.q0) * c.q;
                    c.b2 = -c.q / (b - 1.0);
                    c.c2 = 1.0 + d * b * sp;
                    c.d2 = -d * b;
                    c.e2 = (b - 1.0) / b;
                    c.a3 = (-1.0 / (b - 1.0) - c.q0) * c.q;
                    c.b3 = c.q / (b - 1.0);
                    c.c3 = 1.0 - d * b * sp;
                    c.d3 = d * b;
                    c.e3 = (b - 1.0) / b;
                    c.a4 = ((f64::from(c.qwp - c.q0) - f64::from(d * hp) * pw(base_h, -1.0 / b)) * f64::from(c.q)) as f32;
                    c.b4 = (fd * pw(base_h, -1.0 / b) * f64::from(c.q)) as f32;
                } else {
                    c.b1 = (pw(base_s, 1.0 / b) / f64::from(c.q * d)) as f32;
                    c.a2 = (1.0 + d * b * sp) / (d * b);
                    c.b2 = -1.0 / (d * b);
                    c.c2 = -c.q0 * (b - 1.0) + 1.0;
                    c.d2 = (1.0 - b) / c.q;
                    c.e2 = b / (b - 1.0);
                    c.a3 = (d * b * sp - 1.0) / (d * b);
                    c.b3 = 1.0 / (d * b);
                    c.c3 = 1.0 + c.q0 * (b - 1.0);
                    c.d3 = (b - 1.0) / c.q;
                    c.e3 = b / (b - 1.0);
                    c.a4 = (f64::from(c.q0 - c.qwp) / (fd * pw(base_h, -1.0 / b)) + fhp) as f32;
                    c.b4 = (1.0 / (fd * pw(base_h, -1.0 / b) * f64::from(c.q))) as f32;
                }
                let _ = fb;
            } else if b == 0.0 {
                c.qlp = ex(-d * (sp - lp)) as f32;
                c.q0 = (f64::from(c.qlp) - f64::from(d * lp) * ex(-d * (sp - lp))) as f32;
                c.qwp = (2.0 - ex(-d * (hp - sp))) as f32;
                c.q1 = (f64::from(c.qwp) + f64::from(d * (1.0 - hp)) * ex(-d * (hp - sp))) as f32;
                c.q = 1.0 / (c.q1 - c.q0);
                c.a1 = 0.0;
                if st == StretchType::PayneNormal {
                    c.b1 = (fd * ex(-d * (sp - lp)) * f64::from(c.q)) as f32;
                    c.a2 = -c.q0 * c.q;
                    c.b2 = c.q;
                    c.c2 = -d * sp;
                    c.d2 = d;
                    c.a3 = (2.0 - c.q0) * c.q;
                    c.b3 = -c.q;
                    c.c3 = d * sp;
                    c.d3 = -d;
                    c.a4 = ((f64::from(c.qwp - c.q0) - f64::from(d * hp) * ex(-d * (hp - sp))) * f64::from(c.q)) as f32;
                    c.b4 = (fd * ex(-d * (hp - sp)) * f64::from(c.q)) as f32;
                } else {
                    c.lpt = (c.qlp - c.q0) * c.q;
                    c.spt = (1.0 - c.q0) * c.q;
                    c.hpt = (c.qwp - c.q0) * c.q;
                    c.b1 = (1.0 / (fd * ex(-d * (sp - lp)) * f64::from(c.q))) as f32;
                    c.a2 = sp;
                    c.b2 = 1.0 / d;
                    c.c2 = c.q0;
                    c.d2 = 1.0 / c.q;
                    c.a3 = sp;
                    c.b3 = -1.0 / d;
                    c.c3 = 2.0 - c.q0;
                    c.d3 = -1.0 / c.q;
                    c.a4 = (f64::from(c.q0 - c.qwp) / (fd * ex(-d * (hp - sp))) + fhp) as f32;
                    c.b4 = (1.0 / (fd * ex(-d * (hp - sp)) * f64::from(c.q))) as f32;
                }
            } else {
                let base_s = 1.0 + d * b * (sp - lp);
                let base_h = 1.0 + d * b * (hp - sp);
                c.qlp = pw(base_s, -1.0 / b) as f32;
                c.q0 = (f64::from(c.qlp) - f64::from(d * lp) * pw(base_s, -(1.0 + b) / b)) as f32;
                c.qwp = (2.0 - pw(base_h, -1.0 / b)) as f32;
                c.q1 = (f64::from(c.qwp) + f64::from(d * (1.0 - hp)) * pw(base_h, -(1.0 + b) / b)) as f32;
                c.q = 1.0 / (c.q1 - c.q0);
                if st == StretchType::PayneNormal {
                    c.b1 = (fd * pw(base_s, -(1.0 + b) / b) * f64::from(c.q)) as f32;
                    c.a2 = -c.q0 * c.q;
                    c.b2 = c.q;
                    c.c2 = 1.0 + d * b * sp;
                    c.d2 = -d * b;
                    c.e2 = -1.0 / b;
                    c.a3 = (2.0 - c.q0) * c.q;
                    c.b3 = -c.q;
                    c.c3 = 1.0 - d * b * sp;
                    c.d3 = d * b;
                    c.e3 = -1.0 / b;
                    c.a4 = ((f64::from(c.qwp - c.q0) - f64::from(d * hp) * pw(base_h, -(b + 1.0) / b)) * f64::from(c.q)) as f32;
                    c.b4 = (fd * pw(base_h, -(b + 1.0) / b) * f64::from(c.q)) as f32;
                } else {
                    c.lpt = (c.qlp - c.q0) * c.q;
                    c.spt = (1.0 - c.q0) * c.q;
                    c.hpt = (c.qwp - c.q0) * c.q;
                    c.b1 = (1.0 / (fd * pw(base_s, -(1.0 + b) / b) * f64::from(c.q))) as f32;
                    c.a2 = 1.0 / (d * b) + sp;
                    c.b2 = -1.0 / (d * b);
                    c.c2 = c.q0;
                    c.d2 = 1.0 / c.q;
                    c.e2 = -b;
                    c.a3 = -1.0 / (d * b) + sp;
                    c.b3 = 1.0 / (d * b);
                    c.c3 = 2.0 - c.q0;
                    c.d3 = -1.0 / c.q;
                    c.e3 = -b;
                    c.a4 = (f64::from(c.q0 - c.qwp) / (fd * pw(base_h, -(b + 1.0) / b)) + fhp) as f32;
                    c.b4 = (1.0 / ((fd * pw(base_h, -(b + 1.0) / b)) * f64::from(c.q))) as f32;
                }
            }
        }
        StretchType::Asinh | StretchType::InvAsinh => {
            let s_lp = f64::from(d * d * (sp - lp) * (sp - lp) + 1.0);
            let s_hp = f64::from(d * d * (hp - sp) * (hp - sp) + 1.0);
            c.qlp = (-(f64::from(d * (sp - lp)) + s_lp.sqrt()).ln()) as f32;
            c.q0 = (f64::from(c.qlp) - f64::from(lp * d) * s_lp.powf(-0.5)) as f32;
            c.qwp = (f64::from(d * (hp - sp)) + s_hp.sqrt()).ln() as f32;
            c.q1 = (f64::from(c.qwp) + f64::from((1.0 - hp) * d) * s_hp.powf(-0.5)) as f32;
            c.q = 1.0 / (c.q1 - c.q0);
            c.a1 = 0.0;
            c.b1 = (fd * s_lp.powf(-0.5) * f64::from(c.q)) as f32;
            c.a2 = -c.q0 * c.q;
            c.b2 = -c.q;
            c.c2 = -d;
            c.d2 = d * d;
            c.e2 = sp;
            c.a3 = -c.q0 * c.q;
            c.b3 = c.q;
            c.c3 = d;
            c.d3 = d * d;
            c.e3 = sp;
            c.a4 = ((f64::from(c.qwp) - f64::from(hp * d) * s_hp.powf(-0.5) - f64::from(c.q0)) * f64::from(c.q)) as f32;
            c.b4 = (fd * s_hp.powf(-0.5) * f64::from(c.q)) as f32;
            if st == StretchType::InvAsinh {
                c.lpt = c.a1 + c.b1 * lp;
                let dx = sp - c.e2;
                // C: logf(float + sqrt(double)) evaluates the sum in double.
                c.spt = c.a2 + c.b2 * logf((f64::from(c.c2 * dx) + f64::from(c.d2 * dx * dx + 1.0).sqrt()) as f32);
                c.hpt = c.a4 + c.b4 * hp;
            }
        }
        StretchType::Linear => {}
    }
    c
}

/// Evaluate the transform for one already-clamped input `x ∈ [0,1]`
/// (the engine `GHT_DISPATCH`; `b` is the *original* B used for variant selection).
#[inline]
pub fn eval(x: f32, c: &Coeffs, p: &GhtParams) -> f32 {
    let (lp, sp, hp) = (p.lp, p.sp, p.hp);
    let bcat = if p.b == -1.0 {
        0
    } else if p.b == 0.0 {
        1
    } else {
        2
    };
    match p.stretch {
        StretchType::PayneNormal => {
            let (r1, r2) = match bcat {
                0 => (c.a2 + c.b2 * logf(c.c2 + c.d2 * x), c.a3 + c.b3 * logf(c.c3 + c.d3 * x)),
                1 => (c.a2 + c.b2 * expf(c.c2 + c.d2 * x), c.a3 + c.b3 * expf(c.c3 + c.d3 * x)),
                _ => (c.a2 + c.b2 * powf(c.c2 + c.d2 * x, c.e2), c.a3 + c.b3 * powf(c.c3 + c.d3 * x, c.e3)),
            };
            if x < lp {
                c.b1 * x
            } else if x < sp {
                r1
            } else if x < hp {
                r2
            } else {
                c.a4 + c.b4 * x
            }
        }
        StretchType::PayneInverse => {
            let (r1, r2) = match bcat {
                0 => (c.a2 + c.b2 * expf(c.c2 + c.d2 * x), c.a3 + c.b3 * expf(c.c3 + c.d3 * x)),
                1 => {
                    // With a very strong stretch the exponential underflows at the two ends of the
                    // range: the argument reaches zero there and the value is the end itself.
                    let (u, v) = (c.c2 + c.d2 * x, c.c3 + c.d3 * x);
                    (if u <= 0.0 { lp } else { c.a2 + c.b2 * logf(u) }, if v <= 0.0 { hp } else { c.a3 + c.b3 * logf(v) })
                }
                _ => (c.a2 + c.b2 * powf(c.c2 + c.d2 * x, c.e2), c.a3 + c.b3 * powf(c.c3 + c.d3 * x, c.e3)),
            };
            if x < c.lpt {
                c.b1 * x
            } else if x < c.spt {
                r1
            } else if x < c.hpt {
                r2
            } else {
                let end = c.a4 + c.b4 * x;
                if end.is_finite() { end } else { hp }
            }
        }
        StretchType::Asinh => {
            let dx2 = x - c.e2;
            let r1 = c.a2 + c.b2 * logf(c.c2 * dx2 + (c.d2 * dx2 * dx2 + 1.0).sqrt());
            let dx3 = x - c.e3;
            let r2 = c.a3 + c.b3 * logf(c.c3 * dx3 + (c.d3 * dx3 * dx3 + 1.0).sqrt());
            if x < lp {
                c.a1 + c.b1 * x
            } else if x < sp {
                r1
            } else if x < hp {
                r2
            } else {
                c.a4 + c.b4 * x
            }
        }
        StretchType::InvAsinh => {
            let e1 = expf((c.a2 - x) / c.b2);
            let r1 = c.e2 - (e1 - 1.0 / e1) / (2.0 * c.c2);
            let e2 = expf((c.a3 - x) / c.b3);
            let r2 = c.e3 - (e2 - 1.0 / e2) / (2.0 * c.c3);
            if x < c.lpt {
                (x - c.a1) / c.b1
            } else if x < c.spt {
                r1
            } else if x < c.hpt {
                r2
            } else {
                (x - c.a4) / c.b4
            }
        }
        // The engine `GHT()`: `fmaxf(0.0f, (in - BP) / (1.0f - BP))` (reference: 0 differences,
        // the multiplied form `x * inv - BP * inv` differs by 1 ulp on half the pixels).
        StretchType::Linear => ((x - p.bp) / (1.0 - p.bp)).max(0.0),
    }
}

/// Scalar transform of an arbitrary value (clamps input to `[0,1]`, identity when D = 0).
pub fn transform(x: f32, c: &Coeffs, p: &GhtParams) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if p.d == 0.0 && p.stretch != StretchType::Linear {
        return x;
    }
    eval(x, c, p)
}

/// The engine `rgb_to_hslf` (single-precision RGB-to-HSL conversion used by `-sat`).
#[inline]
fn rgb_to_hsl_plan(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let value = r.max(g).max(b);
    let minimum = r.min(g).min(b);
    let range = value - minimum;
    let lightness = (minimum + value) / 2.0;
    if range == 0.0 {
        return (0.0, 0.0, lightness);
    }
    let saturation = if lightness <= 0.5 { range / (value + minimum) } else { range / (2.0 - value - minimum) };
    let r2 = (value - r) / range;
    let g2 = (value - g) / range;
    let b2 = (value - b) / range;
    let hr = if r == value { if g == minimum { 5.0 + b2 } else { 1.0 - g2 } } else { 0.0 };
    let hg = if g == value { if b == minimum { 1.0 + r2 } else { 3.0 - b2 } } else { 0.0 };
    let hb = if b == value { if r == minimum { 3.0 + g2 } else { 5.0 - r2 } } else { 0.0 };
    ((hr + hg + hb) / 6.0, saturation, lightness)
}

/// The engine `hsl_to_rgbf` (single-precision HSL-to-RGB conversion used by `-sat`).
#[inline]
fn hsl_to_rgb_plan(mut hue: f32, saturation: f32, lightness: f32) -> (f32, f32, f32) {
    hue %= 1.0;
    let value = if lightness <= 0.5 { lightness * (1.0 + saturation) } else { lightness + saturation - lightness * saturation };
    if value <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let minimum = lightness + lightness - value;
    let saturation_value = (value - minimum) / value;
    let h6 = hue * 6.0;
    let sextant = h6 as i32;
    let fraction = h6 - sextant as f32;
    let vsf = value * saturation_value * fraction;
    let middle1 = minimum + vsf;
    let middle2 = value - vsf;
    let r = if sextant == 0 || sextant == 5 {
        value
    } else if sextant == 2 || sextant == 3 {
        minimum
    } else if sextant == 4 {
        middle1
    } else {
        middle2
    };
    let g = if sextant == 1 || sextant == 2 {
        value
    } else if sextant == 4 || sextant == 5 {
        minimum
    } else if sextant == 0 {
        middle1
    } else {
        middle2
    };
    let b = if sextant == 3 || sextant == 4 {
        value
    } else if sextant == 0 || sextant == 1 {
        minimum
    } else if sextant == 2 {
        middle1
    } else {
        middle2
    };
    (r, g, b)
}

/// Apply to an image (the engine `apply_linked_ght_to_fits`).
pub fn apply(img: &mut Image, p: &GhtParams) -> Result<()> {
    p.validate()?;
    apply_inner(img, *p)
}

/// [`apply`] without the range checks of [`GhtParams::validate`]: the engine `autoghs` puts the
/// symmetry point it computed from the statistics straight into the stretch, even when it
/// falls outside `[LP, HP]` or outside `[0, 1]`, which the command line of `ght` refuses.
pub fn apply_unchecked(img: &mut Image, p: &GhtParams) -> Result<()> {
    apply_inner(img, *p)
}

/// One float plane through the independent stretch, alone (the engine
/// `apply_ght_to_fits_channel`): the samples clipped to `[0, 1]`, zero kept, the others through
/// GHTp, whose result is not clipped (a negative symmetry point gives negative values).
pub fn apply_plane_unchecked(plane: &mut [f32], p: &GhtParams) {
    let c = setup(p.b, p.d, p.lp, p.sp, p.hp, p.stretch);
    crate::parx::each_mut(plane, |v| {
        let x = v.clamp(0.0, 1.0);
        *v = if x == 0.0 { 0.0 } else { transform(x, &c, p) };
    });
}

fn apply_inner(img: &mut Image, mut p: GhtParams) -> Result<()> {
    if !p.channels.0.iter().any(|&b| b) {
        return Err(Error::param("channels", "no channel selected"));
    }
    if p.colour == ColourModel::Saturation {
        if img.channels() != 3 {
            return Err(Error::param("image", "cannot apply saturation stretch to a mono image"));
        }
        // The reference enforces this while it reads the non-linear arguments; `linstretch`
        // takes the `-sat` flag as well but has no such check, and its saturation path ignores
        // the channel selection because it stretches the frame as a whole.
        if p.stretch != StretchType::Linear && !p.channels.all() {
            return Err(Error::param("channels", "saturation stretch requires that all channels must be selected"));
        }
        let c = setup(p.b, p.d, p.lp, p.sp, p.hp, p.stretch);
        let Some([red, green, blue]) = img.rgb_planes_mut() else { return Err(Error::param("image", "RGB planes are unavailable")) };
        {
            // Every pixel is its own: the blocks run on every core with the same body.
            use rayon::prelude::*;
            red.par_chunks_mut(1 << 14).zip(green.par_chunks_mut(1 << 14)).zip(blue.par_chunks_mut(1 << 14)).for_each(
                |((red, green), blue)| {
                    for index in 0..red.len() {
                        let (hue, saturation, lightness) = rgb_to_hsl_plan(red[index], green[index], blue[index]);
                        let saturation = saturation.max(0.0).min(1.0);
                        // `apply_linked_ght_to_fbuf_indep` special-cases zero saturation before GHTp.
                        let stretched_saturation = if saturation == 0.0 { 0.0 } else { transform(saturation, &c, &p) };
                        let (r, g, b) = hsl_to_rgb_plan(hue, stretched_saturation, lightness);
                        red[index] = r;
                        green[index] = g;
                        blue[index] = b;
                    }
                },
            );
        }
        return Ok(());
    }
    let c = setup(p.b, p.d, p.lp, p.sp, p.hp, p.stretch);
    let lum = img.channels() == 3 && p.stretch != StretchType::Linear && p.colour != ColourModel::Independent;
    if p.d == 0.0 && p.stretch != StretchType::Linear {
        img.map_inplace(|v| v.clamp(0.0, 1.0));
        return Ok(());
    }
    if !lum {
        for (ch, plane) in img.planes_mut().enumerate() {
            let active = p.channels.get(ch);
            // `apply_linked_ght_to_fbuf_indep`: a zero stays zero, GHTp is not asked.
            crate::parx::each_mut(plane, |v| {
                let x = v.clamp(0.0, 1.0);
                *v = if active { if x == 0.0 { 0.0 } else { eval(x, &c, &p) } } else { x };
            });
        }
        return Ok(());
    }
    let mask = p.channels.0;
    let active = mask.iter().filter(|&&b| b).count() as f32;
    if !p.channels.all() && p.colour == ColourModel::HumanLuminance {
        p.colour = ColourModel::EvenLuminance;
    }
    let w = if p.colour == ColourModel::EvenLuminance { [1.0 / active; 3] } else { [0.2126f32, 0.7152, 0.0722] };
    let mf = [f32::from(u8::from(mask[0])), f32::from(u8::from(mask[1])), f32::from(u8::from(mask[2]))];
    let Some([r, g, b]) = img.rgb_planes_mut() else { return Ok(()) };
    let n = r.len();
    // The engine: `stretch_factor = (fbar == 0.f) ? 0.f : sfbar / fbar`.
    let stretch_factor = |f: [f32; 3]| {
        let fbar = mf[0] * w[0] * f[0] + mf[1] * w[1] * f[1] + mf[2] * w[2] * f[2];
        let sfbar = eval(fbar, &c, &p);
        if fbar == 0.0 { 0.0 } else { sfbar / fbar }
    };
    match p.clip {
        ClipMode::Clip => {
            {
                // Every pixel is its own: the blocks run on every core with the same body.
                use rayon::prelude::*;
                r.par_chunks_mut(1 << 14).zip(g.par_chunks_mut(1 << 14)).zip(b.par_chunks_mut(1 << 14)).for_each(|((r, g), b)| {
                    crate::parx::simd(|| {
                        for i in 0..r.len() {
                            let f = [r[i].clamp(0.0, 1.0), g[i].clamp(0.0, 1.0), b[i].clamp(0.0, 1.0)];
                            let s = stretch_factor(f);
                            let o = [(f[0] * s).clamp(0.0, 1.0), (f[1] * s).clamp(0.0, 1.0), (f[2] * s).clamp(0.0, 1.0)];
                            r[i] = if mask[0] { o[0] } else { f[0] };
                            g[i] = if mask[1] { o[1] } else { f[1] };
                            b[i] = if mask[2] { o[2] } else { f[2] };
                        }
                    })
                });
            }
        }
        ClipMode::RgbBlend => {
            {
                // Every pixel is its own: the blocks run on every core with the same body.
                use rayon::prelude::*;
                r.par_chunks_mut(1 << 14).zip(g.par_chunks_mut(1 << 14)).zip(b.par_chunks_mut(1 << 14)).for_each(|((r, g), b)| {
                    crate::parx::simd(|| {
                        for i in 0..r.len() {
                            let f = [r[i].clamp(0.0, 1.0), g[i].clamp(0.0, 1.0), b[i].clamp(0.0, 1.0)];
                            let s = stretch_factor(f);
                            let sf = [f[0] * s, f[1] * s, f[2] * s];
                            let tf = [
                                if mask[0] { eval(f[0], &c, &p) } else { 0.0 },
                                if mask[1] { eval(f[1], &c, &p) } else { 0.0 },
                                if mask[2] { eval(f[2], &c, &p) } else { 0.0 },
                            ];
                            let o = rgbblend(sf, tf, sf, mask, 1.0);
                            r[i] = if mask[0] { o[0] } else { f[0] };
                            g[i] = if mask[1] { o[1] } else { f[1] };
                            b[i] = if mask[2] { o[2] } else { f[2] };
                        }
                    })
                });
            }
        }
        ClipMode::Rescale => {
            {
                // Every pixel is its own: the blocks run on every core with the same body.
                use rayon::prelude::*;
                r.par_chunks_mut(1 << 14).zip(g.par_chunks_mut(1 << 14)).zip(b.par_chunks_mut(1 << 14)).for_each(|((r, g), b)| {
                    crate::parx::simd(|| {
                        for i in 0..r.len() {
                            let f = [r[i].clamp(0.0, 1.0), g[i].clamp(0.0, 1.0), b[i].clamp(0.0, 1.0)];
                            let s = stretch_factor(f);
                            let mut o = [f[0] * s, f[1] * s, f[2] * s];
                            let mx = o[0].max(o[1]).max(o[2]);
                            if mx > 1.0 {
                                let inv = 1.0 / mx;
                                o = [o[0] * inv, o[1] * inv, o[2] * inv];
                            }
                            r[i] = if mask[0] { o[0] } else { f[0] };
                            g[i] = if mask[1] { o[1] } else { f[1] };
                            b[i] = if mask[2] { o[2] } else { f[2] };
                        }
                    })
                });
            }
        }
        ClipMode::RescaleGlobal => {
            let highest: Vec<f32> = crate::parx::collect_range(n, |i| {
                let f = [r[i].clamp(0.0, 1.0), g[i].clamp(0.0, 1.0), b[i].clamp(0.0, 1.0)];
                let s = stretch_factor(f);
                (f[0] * s).max(f[1] * s).max(f[2] * s)
            });
            let gmax = crate::parx::extremes(&highest).1.max(f32::MIN);
            drop(highest);
            // The engine `apply_linked_ght_to_fbuf_lum` RESCALEGLOBAL: `globalmax` starts at
            // `-FLT_MAX` and the second pass multiplies by
            // `inv_globalmax = (globalmax > 0) ? 1 / globalmax : 1`. A black frame leaves
            // `globalmax` at 0 and stays black; the division `(f * s) / gmax` this replaces
            // turned every pixel into NaN.
            let inv_globalmax = if gmax > 0.0 { 1.0 / gmax } else { 1.0 };
            {
                // Every pixel is its own: the blocks run on every core with the same body.
                use rayon::prelude::*;
                r.par_chunks_mut(1 << 14).zip(g.par_chunks_mut(1 << 14)).zip(b.par_chunks_mut(1 << 14)).for_each(|((r, g), b)| {
                    crate::parx::simd(|| {
                        for i in 0..r.len() {
                            let f = [r[i].max(0.0), g[i].max(0.0), b[i].max(0.0)];
                            // `stretch_factor = sfbar / fbar * inv_globalmax` first, then the
                            // channel is scaled, as in the engine.
                            let s = stretch_factor(f) * inv_globalmax;
                            r[i] = if mask[0] { f[0] * s } else { f[0] };
                            g[i] = if mask[1] { f[1] * s } else { f[1] };
                            b[i] = if mask[2] { f[2] * s } else { f[2] };
                        }
                    })
                });
            }
        }
    }
    Ok(())
}

/// Apply to an image the engine holds as 16-bit integers (`apply_linked_ght_to_Wbuf_indep` and
/// `apply_linked_ght_to_Wbuf_lum`): a 65536-entry LUT `roundf_to_WORD(65535 GHTp(i / 65535))`,
/// the luminance of colour modes quantised to a WORD before the lookup, every output rounded
/// to a WORD. Samples are stored as `adu / 65535` on input and output.
pub fn apply_u16(img: &mut Image, p: &GhtParams) -> Result<()> {
    p.validate()?;
    apply_u16_inner(img, *p)
}

/// [`apply_u16`] without the range checks, for `autoghs` (see [`apply_unchecked`]).
pub fn apply_u16_unchecked(img: &mut Image, p: &GhtParams) -> Result<()> {
    apply_u16_inner(img, *p)
}

fn apply_u16_inner(img: &mut Image, mut p: GhtParams) -> Result<()> {
    if !p.channels.0.iter().any(|&b| b) {
        return Err(Error::param("channels", "no channel selected"));
    }
    let c = setup(p.b, p.d, p.lp, p.sp, p.hp, p.stretch);
    let invnorm = 1.0f32 / 65535.0;
    // The curve does not depend on the colour model, so a copy taken now stays valid after
    // the human-to-even fallback below.
    let curve = p;
    let ghtp = |x: f32| transform(x, &c, &curve);
    let lut: Vec<u16> = (0..=65535u32).map(|i| roundf_to_word(65535.0 * ghtp(i as f32 * invnorm))).collect();
    let out = |w: u16| f32::from(w) / 65535.0;
    if p.colour == ColourModel::Saturation {
        if img.channels() != 3 {
            return Err(Error::param("image", "cannot apply saturation stretch to a mono image"));
        }
        // The reference enforces this while it reads the non-linear arguments; `linstretch`
        // takes the `-sat` flag as well but has no such check, and its saturation path ignores
        // the channel selection because it stretches the frame as a whole.
        if p.stretch != StretchType::Linear && !p.channels.all() {
            return Err(Error::param("channels", "saturation stretch requires that all channels must be selected"));
        }
        let Some([red, green, blue]) = img.rgb_planes_mut() else { return Err(Error::param("image", "RGB planes are unavailable")) };
        {
            // Every pixel is its own: the blocks run on every core with the same body.
            use rayon::prelude::*;
            red.par_chunks_mut(1 << 14).zip(green.par_chunks_mut(1 << 14)).zip(blue.par_chunks_mut(1 << 14)).for_each(
                |((red, green), blue)| {
                    for index in 0..red.len() {
                        let rgb = [word_of(red[index]), word_of(green[index]), word_of(blue[index])];
                        let rgb = rgb.map(|word| f32::from(word) / 65535.0);
                        let (hue, saturation, lightness) = rgb_to_hsl_plan(rgb[0], rgb[1], rgb[2]);
                        let hue = roundf_to_word(hue * 65535.0);
                        let saturation = roundf_to_word(saturation * 65535.0);
                        let lightness = roundf_to_word(lightness * 65535.0);
                        let saturation = lut[usize::from(saturation)];
                        let (r, g, b) =
                            hsl_to_rgb_plan(f32::from(hue) / 65535.0, f32::from(saturation) / 65535.0, f32::from(lightness) / 65535.0);
                        red[index] = out(roundf_to_word(65535.0 * r));
                        green[index] = out(roundf_to_word(65535.0 * g));
                        blue[index] = out(roundf_to_word(65535.0 * b));
                    }
                },
            );
        }
        return Ok(());
    }
    let lum = img.channels() == 3 && p.stretch != StretchType::Linear && p.colour != ColourModel::Independent;
    if !lum {
        for (ch, plane) in img.planes_mut().enumerate() {
            if p.channels.get(ch) {
                crate::parx::each_mut(plane, |v| {
                    *v = out(lut[usize::from(word_of(*v))]);
                });
            }
        }
        return Ok(());
    }
    let mask = p.channels.0;
    let active = mask.iter().filter(|&&b| b).count() as f32;
    if !p.channels.all() && p.colour == ColourModel::HumanLuminance {
        p.colour = ColourModel::EvenLuminance;
    }
    let w = if p.colour == ColourModel::EvenLuminance { [1.0 / active; 3] } else { [0.2126f32, 0.7152, 0.0722] };
    let mf = [f32::from(u8::from(mask[0])), f32::from(u8::from(mask[1])), f32::from(u8::from(mask[2]))];
    let clip = p.clip;
    let Some([r, g, b]) = img.rgb_planes_mut() else { return Ok(()) };
    let n = r.len();
    let words = |i: usize, r: &[f32], g: &[f32], b: &[f32]| [word_of(r[i]), word_of(g[i]), word_of(b[i])];
    if clip == ClipMode::RescaleGlobal {
        // The engine takes the global maximum from the first (LUT) pass, where the luminance is
        // quantised to a WORD, and computes the outputs in a second pass with the float GHTp of
        // the exact luminance.
        let mut gmax = f32::MIN;
        let mut sfs = Vec::with_capacity(n);
        for i in 0..n {
            let wv = words(i, r, g, b);
            let f = [f32::from(wv[0]) * invnorm, f32::from(wv[1]) * invnorm, f32::from(wv[2]) * invnorm];
            let fbar_w = roundf_to_word(65535.0 * (mf[0] * w[0] * f[0] + mf[1] * w[1] * f[1] + mf[2] * w[2] * f[2]));
            let s_lut = if fbar_w == 0 { 0.0 } else { f32::from(lut[usize::from(fbar_w)]) / f32::from(fbar_w) };
            gmax = gmax.max((f[0] * s_lut).max((f[1] * s_lut).max(f[2] * s_lut)));
            let fbar = mf[0] * w[0] * f[0] + mf[1] * w[1] * f[1] + mf[2] * w[2] * f[2];
            let s = if fbar == 0.0 { 0.0 } else { ghtp(fbar) / fbar };
            let sf = [f[0] * s, f[1] * s, f[2] * s];
            sfs.push((wv, sf));
        }
        for (i, (wv, sf)) in sfs.into_iter().enumerate() {
            let o = |ch: usize| if mask[ch] { roundf_to_word(65535.0 * (sf[ch] / gmax)) } else { wv[ch] };
            r[i] = out(o(0));
            g[i] = out(o(1));
            b[i] = out(o(2));
        }
        return Ok(());
    }
    {
        // Every pixel is its own: the blocks run on every core with the same body.
        use rayon::prelude::*;
        r.par_chunks_mut(1 << 14).zip(g.par_chunks_mut(1 << 14)).zip(b.par_chunks_mut(1 << 14)).for_each(|((r, g), b)| {
            crate::parx::simd(|| {
                for i in 0..r.len() {
                    let wv = words(i, r, g, b);
                    let mut f = [f32::from(wv[0]) * invnorm, f32::from(wv[1]) * invnorm, f32::from(wv[2]) * invnorm];
                    if clip == ClipMode::RgbBlend {
                        f = [f[0].clamp(0.0, 1.0), f[1].clamp(0.0, 1.0), f[2].clamp(0.0, 1.0)];
                    }
                    let fbar = roundf_to_word(65535.0 * (mf[0] * w[0] * f[0] + mf[1] * w[1] * f[1] + mf[2] * w[2] * f[2]));
                    let sfbar = lut[usize::from(fbar)];
                    let s = if fbar == 0 { 0.0 } else { f32::from(sfbar) / f32::from(fbar) };
                    let mut sf = [f[0] * s, f[1] * s, f[2] * s];
                    let o: [u16; 3] = match clip {
                        ClipMode::Clip => std::array::from_fn(|ch| if mask[ch] { roundf_to_word(65535.0 * sf[ch]) } else { wv[ch] }),
                        ClipMode::RgbBlend => {
                            let tf: [f32; 3] = std::array::from_fn(|ch| {
                                if mask[ch] { invnorm * f32::from(lut[usize::from(roundf_to_word(65535.0 * f[ch]))]) } else { 0.0 }
                            });
                            let blended = rgbblend(sf, tf, sf, mask, 1.0);
                            std::array::from_fn(|ch| roundf_to_word(65535.0 * if mask[ch] { blended[ch] } else { f[ch] }))
                        }
                        _ => {
                            let mx = sf[0].max(sf[1]).max(sf[2]);
                            let inv = 1.0 / mx;
                            if mx > 1.0 {
                                sf = [sf[0] * inv, sf[1] * inv, sf[2] * inv];
                            }
                            std::array::from_fn(|ch| if mask[ch] { roundf_to_word(65535.0 * sf[ch]) } else { wv[ch] })
                        }
                    };
                    r[i] = out(o[0]);
                    g[i] = out(o[1]);
                    b[i] = out(o[2]);
                }
            })
        });
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn u16_path_rounds_through_the_lut() {
        let mut img = Image::from_planar(3, 1, 1, vec![0.0, 1000.0 / 65535.0, 1.0]).unwrap();
        let p = GhtParams { d: 2.0, b: 0.0, sp: 0.0, lp: 0.0, hp: 1.0, ..Default::default() };
        apply_u16(&mut img, &p).unwrap();
        for v in img.data() {
            let w = f64::from(*v) * 65535.0;
            assert!((w - w.round()).abs() < 1e-3, "{w} is not a WORD");
        }
        assert_eq!(word_of(img.data()[2]), 65535);
    }

    fn params(st: StretchType, b: f32) -> GhtParams {
        GhtParams { d: 5.0f64.exp_m1() as f32, b, sp: 0.1, lp: 0.02, hp: 0.9, stretch: st, ..Default::default() }
    }

    #[test]
    fn monotone_and_endpoints() {
        for st in [StretchType::PayneNormal, StretchType::Asinh] {
            for b in [-1.0f32, -0.5, 0.0, 2.0, 6.0] {
                if st == StretchType::Asinh && b != 0.0 {
                    continue;
                }
                let p = params(st, b);
                let c = setup(p.b, p.d, p.lp, p.sp, p.hp, p.stretch);
                assert!(transform(0.0, &c, &p).abs() < 1e-5, "{st:?} b={b}");
                assert!((transform(1.0, &c, &p) - 1.0).abs() < 1e-4, "{st:?} b={b}: {}", transform(1.0, &c, &p));
                let mut prev = -1.0;
                for i in 0..=1000 {
                    let y = transform(i as f32 / 1000.0, &c, &p);
                    assert!(y >= prev - 1e-6, "{st:?} b={b} not monotone at {i}");
                    prev = y;
                }
            }
        }
    }

    #[test]
    fn inverse_undoes_forward() {
        for (fwd, inv, b) in [
            (StretchType::PayneNormal, StretchType::PayneInverse, 0.0f32),
            (StretchType::PayneNormal, StretchType::PayneInverse, 3.0),
            (StretchType::PayneNormal, StretchType::PayneInverse, -0.5),
            (StretchType::Asinh, StretchType::InvAsinh, 0.0),
        ] {
            let pf = params(fwd, b);
            // moderate D: strong stretches saturate in f32 and the inverse is ill-conditioned
            let pf = GhtParams { d: 2.0f64.exp_m1() as f32, ..pf };
            let pi = GhtParams { stretch: inv, ..pf };
            let cf = setup(pf.b, pf.d, pf.lp, pf.sp, pf.hp, pf.stretch);
            let ci = setup(pi.b, pi.d, pi.lp, pi.sp, pi.hp, pi.stretch);
            for i in 1..100 {
                let x = i as f32 / 100.0;
                let y = transform(x, &cf, &pf);
                if y > 0.999 {
                    continue;
                }
                let back = transform(y, &ci, &pi);
                assert!((back - x).abs() < 2e-3, "{fwd:?} b={b} x={x} y={y} back={back}");
            }
        }
    }

    /// A black frame under `rescaleglobal`: the engine `inv_globalmax = (globalmax > 0) ? 1 /
    /// globalmax : 1` leaves the zeros alone, the old `(f * s) / gmax` produced NaN everywhere.
    #[test]
    fn rescale_global_keeps_a_black_frame_black() {
        for colour in [ColourModel::HumanLuminance, ColourModel::EvenLuminance] {
            let mut img = Image::from_planar(1, 1, 3, vec![0.0, 0.0, 0.0]).unwrap();
            let p = GhtParams { clip: ClipMode::RescaleGlobal, colour, ..params(StretchType::PayneNormal, 0.0) };
            apply(&mut img, &p).unwrap();
            assert_eq!(img.data(), &[0.0, 0.0, 0.0], "{colour:?}");
            let mut img = Image::from_planar(1, 1, 3, vec![0.0, 0.0, 0.0]).unwrap();
            apply_u16(&mut img, &p).unwrap();
            assert_eq!(img.data(), &[0.0, 0.0, 0.0], "{colour:?} u16");
        }
    }

    #[test]
    fn identity_when_d_zero_and_linear_bp() {
        let mut img = Image::from_planar(3, 1, 1, vec![-0.5, 0.3, 1.5]).unwrap();
        apply(&mut img, &GhtParams::default()).unwrap();
        assert_eq!(img.data(), &[0.0, 0.3, 1.0]);
        let mut img = Image::from_planar(2, 1, 1, vec![0.1, 0.55]).unwrap();
        apply(&mut img, &GhtParams { stretch: StretchType::Linear, bp: 0.1, ..Default::default() }).unwrap();
        assert!(img.data()[0].abs() < 1e-7 && (img.data()[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn luminance_modes_stay_in_range() {
        for clip in [ClipMode::Clip, ClipMode::Rescale, ClipMode::RgbBlend, ClipMode::RescaleGlobal] {
            for colour in [ColourModel::HumanLuminance, ColourModel::EvenLuminance] {
                let mut img = Image::from_planar(2, 1, 3, vec![0.05, 0.6, 0.02, 0.9, 0.01, 0.3]).unwrap();
                let p = GhtParams { colour, clip, ..params(StretchType::PayneNormal, 1.0) };
                apply(&mut img, &p).unwrap();
                assert!(img.data().iter().all(|v| (-1e-6..=1.0 + 1e-5).contains(v)), "{clip:?} {colour:?} {:?}", img.data());
            }
        }
    }

    #[test]
    fn plan_cli_d_uses_expm1() {
        let p = GhtParams::default().from_plan_cli_d(1.0);
        assert!((p.d - (std::f32::consts::E - 1.0)).abs() < 1e-6);
        assert!(GhtParams { lp: 0.5, sp: 0.2, ..Default::default() }.validate().is_err());
    }

    #[test]
    fn saturation_model_stretches_hsl_saturation_and_preserves_hue_and_lightness() {
        let mut image = Image::from_planar(1, 1, 3, vec![0.72, 0.31, 0.18]).unwrap();
        let before = rgb_to_hsl_plan(0.72, 0.31, 0.18);
        let params = GhtParams {
            d: 2.0f64.exp_m1() as f32,
            b: 0.0,
            lp: 0.02,
            sp: 0.2,
            hp: 0.95,
            colour: ColourModel::Saturation,
            ..Default::default()
        };
        apply(&mut image, &params).unwrap();
        let after = rgb_to_hsl_plan(image.plane(0).unwrap()[0], image.plane(1).unwrap()[0], image.plane(2).unwrap()[0]);
        assert!(after.1 > before.1, "saturation should increase: {before:?} -> {after:?}");
        assert!((after.0 - before.0).abs() < 2e-6, "hue should remain: {before:?} -> {after:?}");
        assert!((after.2 - before.2).abs() < 2e-6, "lightness should remain: {before:?} -> {after:?}");
    }

    #[test]
    fn saturation_model_keeps_the_hsl_colour_when_d_is_zero() {
        let input = [0.72, 0.31, 0.18];
        for stretch in [StretchType::PayneNormal, StretchType::PayneInverse, StretchType::Asinh, StretchType::InvAsinh] {
            let mut image = Image::from_planar(1, 1, 3, input.to_vec()).unwrap();
            let params = GhtParams { stretch, colour: ColourModel::Saturation, ..Default::default() };
            apply(&mut image, &params).unwrap();
            for (actual, expected) in image.data().iter().zip(input) {
                assert!((actual - expected).abs() < 2e-6, "{stretch:?}: {actual} != {expected}");
            }
        }
    }

    #[test]
    fn saturation_model_rejects_mono_and_channel_subsets() {
        let params = GhtParams { d: 2.0, colour: ColourModel::Saturation, ..Default::default() };
        let mut mono = Image::from_planar(1, 1, 1, vec![0.5]).unwrap();
        assert!(apply(&mut mono, &params).is_err());
        let mut rgb = Image::from_planar(1, 1, 3, vec![0.5, 0.4, 0.3]).unwrap();
        let partial = GhtParams { channels: ChannelMask([true, false, true]), ..params };
        assert!(apply(&mut rgb, &partial).is_err());
    }
}
