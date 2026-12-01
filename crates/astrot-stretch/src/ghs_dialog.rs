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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use astrot_stats::platform::{expf, logf, powf};

use crate::{
    ClipMode,
    ght::{Coeffs, ColourModel, GhtParams, StretchType},
    rgbblend,
};

/// Apply TStar's floating-point GHS transform to an image.
///
/// The menu dialog keeps samples in normalized `f32`, including images loaded from U8/U16
/// FITS. For non-linear modes, a nonzero black point is applied to the input and LP/SP/HP are
/// shifted before the curve coefficients are set up. RGB luminance, saturation and all four
/// clipping modes follow `TStar/src/ImageBuffer.cpp::applyGHS`.
pub fn apply(img: &mut Image, params: &GhtParams) -> Result<()> {
    validate(params)?;

    let mut curve = *params;
    if params.stretch != StretchType::Linear && params.bp > 0.0 {
        let denominator = 1.0 - params.bp;
        if denominator > 1e-6 {
            let inverse_denominator = 1.0 / denominator;
            curve.sp = (params.sp - params.bp) * inverse_denominator;
            curve.lp = (params.lp - params.bp) * inverse_denominator;
            curve.hp = (params.hp - params.bp) * inverse_denominator;
        }
    }
    let coeffs = setup_tstar_curve(curve.b, curve.d, curve.lp, curve.sp, curve.hp, curve.stretch);
    let transform = |value: f32| compute(value, &curve, &coeffs);
    let channels = img.channels();

    // ImageBuffer::applyGHS ignores the RGB channel toggles for mono images. Independent RGB
    // mode processes each selected plane without clipping the curve output afterward.
    if channels != 3 || params.colour == ColourModel::Independent {
        for (channel, plane) in img.planes_mut().enumerate() {
            if channels == 3 && !params.channels.get(channel) {
                continue;
            }
            crate::parx::each_mut(plane, |value| {
                *value = transform(clamp_unit(*value));
            });
        }
        return Ok(());
    }

    let Some([red, green, blue]) = img.rgb_planes_mut() else {
        return Ok(());
    };
    const BLOCK: usize = 1 << 14;
    if params.colour == ColourModel::Saturation {
        let run_sat = |rc: &mut [f32], gc: &mut [f32], bc: &mut [f32]| {
            crate::parx::simd(|| {
                for index in 0..rc.len() {
                    let (hue, saturation, lightness) = rgb_to_hsl(rc[index], gc[index], bc[index]);
                    let saturation = clamp_unit(saturation);
                    let stretched_saturation = if saturation == 0.0 { 0.0 } else { transform(saturation) };
                    let (r, g, b) = hsl_to_rgb(hue, stretched_saturation, lightness);
                    rc[index] = r;
                    gc[index] = g;
                    bc[index] = b;
                }
            });
        };
        if red.len() < crate::parx::MIN_LEN {
            run_sat(red, green, blue);
        } else {
            use rayon::prelude::*;
            red.par_chunks_mut(BLOCK)
                .zip(green.par_chunks_mut(BLOCK))
                .zip(blue.par_chunks_mut(BLOCK))
                .for_each(|((rc, gc), bc)| run_sat(rc, gc, bc));
        }
        return Ok(());
    }

    let active = params.channels.0;
    let active_count = active.iter().filter(|&&enabled| enabled).count();
    let weights = if params.colour == ColourModel::EvenLuminance || active_count < 3 {
        [1.0 / active_count as f32; 3]
    } else {
        [0.2126_f32, 0.7152_f32, 0.0722_f32]
    };
    let use_rgb_blend = params.clip == ClipMode::RgbBlend;
    let stretch_rgb = |values: [f32; 3]| {
        let luminance = (if active[0] { weights[0] * values[0] } else { 0.0 })
            + (if active[1] { weights[1] * values[1] } else { 0.0 })
            + (if active[2] { weights[2] * values[2] } else { 0.0 });
        let stretched_luminance = if luminance == 0.0 { 0.0 } else { transform(clamp_unit(luminance)) };
        let factor = if luminance == 0.0 { 0.0 } else { stretched_luminance / luminance };
        let luminance_scaled = [values[0] * factor, values[1] * factor, values[2] * factor];
        let independently_stretched = if use_rgb_blend {
            [
                if active[0] && values[0] != 0.0 { transform(values[0]) } else { 0.0 },
                if active[1] && values[1] != 0.0 { transform(values[1]) } else { 0.0 },
                if active[2] && values[2] != 0.0 { transform(values[2]) } else { 0.0 },
            ]
        } else {
            [0.0; 3]
        };
        (luminance_scaled, independently_stretched)
    };

    let parallel = red.len() >= crate::parx::MIN_LEN;
    match params.clip {
        ClipMode::Clip => {
            let run = |rc: &mut [f32], gc: &mut [f32], bc: &mut [f32]| {
                crate::parx::simd(|| {
                    for index in 0..rc.len() {
                        let values = [clamp_unit(rc[index]), clamp_unit(gc[index]), clamp_unit(bc[index])];
                        let (scaled, _) = stretch_rgb(values);
                        rc[index] = if active[0] { clamp_unit(scaled[0]) } else { values[0] };
                        gc[index] = if active[1] { clamp_unit(scaled[1]) } else { values[1] };
                        bc[index] = if active[2] { clamp_unit(scaled[2]) } else { values[2] };
                    }
                });
            };
            if parallel {
                use rayon::prelude::*;
                red.par_chunks_mut(BLOCK)
                    .zip(green.par_chunks_mut(BLOCK))
                    .zip(blue.par_chunks_mut(BLOCK))
                    .for_each(|((rc, gc), bc)| run(rc, gc, bc));
            } else {
                run(red, green, blue);
            }
        }
        ClipMode::RgbBlend => {
            let run = |rc: &mut [f32], gc: &mut [f32], bc: &mut [f32]| {
                crate::parx::simd(|| {
                    for index in 0..rc.len() {
                        let values = [clamp_unit(rc[index]), clamp_unit(gc[index]), clamp_unit(bc[index])];
                        let (scaled, independently_stretched) = stretch_rgb(values);
                        let output = rgbblend(scaled, independently_stretched, values, active, 1.0);
                        rc[index] = output[0];
                        gc[index] = output[1];
                        bc[index] = output[2];
                    }
                });
            };
            if parallel {
                use rayon::prelude::*;
                red.par_chunks_mut(BLOCK)
                    .zip(green.par_chunks_mut(BLOCK))
                    .zip(blue.par_chunks_mut(BLOCK))
                    .for_each(|((rc, gc), bc)| run(rc, gc, bc));
            } else {
                run(red, green, blue);
            }
        }
        ClipMode::Rescale => {
            let run = |rc: &mut [f32], gc: &mut [f32], bc: &mut [f32]| {
                crate::parx::simd(|| {
                    for index in 0..rc.len() {
                        let values = [clamp_unit(rc[index]), clamp_unit(gc[index]), clamp_unit(bc[index])];
                        let (mut scaled, _) = stretch_rgb(values);
                        let maximum = scaled[0].max(scaled[1]).max(scaled[2]);
                        if maximum > 1.0 {
                            let inverse_maximum = 1.0 / maximum;
                            scaled = [scaled[0] * inverse_maximum, scaled[1] * inverse_maximum, scaled[2] * inverse_maximum];
                        }
                        rc[index] = if active[0] { scaled[0] } else { values[0] };
                        gc[index] = if active[1] { scaled[1] } else { values[1] };
                        bc[index] = if active[2] { scaled[2] } else { values[2] };
                    }
                });
            };
            if parallel {
                use rayon::prelude::*;
                red.par_chunks_mut(BLOCK)
                    .zip(green.par_chunks_mut(BLOCK))
                    .zip(blue.par_chunks_mut(BLOCK))
                    .for_each(|((rc, gc), bc)| run(rc, gc, bc));
            } else {
                run(red, green, blue);
            }
        }
        ClipMode::RescaleGlobal => {
            let run = |rc: &mut [f32], gc: &mut [f32], bc: &mut [f32]| -> f32 {
                crate::parx::simd(|| {
                    let mut local_max = -f32::MAX;
                    for index in 0..rc.len() {
                        let values = [clamp_unit(rc[index]), clamp_unit(gc[index]), clamp_unit(bc[index])];
                        let (scaled, _) = stretch_rgb(values);
                        let maximum = scaled[0].max(scaled[1]).max(scaled[2]);
                        if maximum > local_max {
                            local_max = maximum;
                        }
                        rc[index] = if active[0] { scaled[0] } else { values[0] };
                        gc[index] = if active[1] { scaled[1] } else { values[1] };
                        bc[index] = if active[2] { scaled[2] } else { values[2] };
                    }
                    local_max
                })
            };
            let global_maximum = if parallel {
                use rayon::prelude::*;
                red.par_chunks_mut(BLOCK)
                    .zip(green.par_chunks_mut(BLOCK))
                    .zip(blue.par_chunks_mut(BLOCK))
                    .map(|((rc, gc), bc)| run(rc, gc, bc))
                    .reduce(|| -f32::MAX, |a, b| if b > a { b } else { a })
            } else {
                run(red, green, blue)
            };
            if global_maximum > 0.0 {
                let inverse_maximum = 1.0 / global_maximum;
                if active[0] {
                    crate::parx::each_mut(red, |v| *v *= inverse_maximum);
                }
                if active[1] {
                    crate::parx::each_mut(green, |v| *v *= inverse_maximum);
                }
                if active[2] {
                    crate::parx::each_mut(blue, |v| *v *= inverse_maximum);
                }
            }
        }
    }
    Ok(())
}

fn validate(params: &GhtParams) -> Result<()> {
    params.validate()?;
    let values = [params.d, params.b, params.sp, params.lp, params.hp, params.bp];
    if !values.iter().all(|value| value.is_finite())
        || !(0.0..=10.0).contains(&params.d)
        || !(-5.0..=15.0).contains(&params.b)
        || !(0.0..=1.0).contains(&params.sp)
        || params.lp < 0.0
        || params.lp > params.sp
        || params.hp < params.sp
        || params.hp > 1.0
        || !(0.0..=0.3).contains(&params.bp)
    {
        return Err(Error::param("ghs", "parameters are outside the GHS ranges"));
    }
    if !params.channels.0.iter().any(|&enabled| enabled) {
        return Err(Error::param("channels", "no channel selected"));
    }
    Ok(())
}

#[allow(clippy::many_single_char_names)]
fn setup_tstar_curve(b_in: f32, d: f32, lp: f32, sp: f32, hp: f32, stretch: StretchType) -> Coeffs {
    let mut c = Coeffs::default();
    if d == 0.0 || stretch == StretchType::Linear {
        return c;
    }
    match stretch {
        StretchType::PayneNormal => {
            let mut b = b_in;
            if b == -1.0 {
                c.qlp = -log1p_f32(d * (sp - lp));
                c.q0 = c.qlp - d * lp / (1.0 + d * (sp - lp));
                c.qwp = log1p_f32(d * (hp - sp));
                c.q1 = c.qwp + d * (1.0 - hp) / (1.0 + d * (hp - sp));
                c.q = 1.0 / (c.q1 - c.q0);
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
            } else if b < 0.0 {
                b = -b;
                let base_s = 1.0 + d * b * (sp - lp);
                let base_h = 1.0 + d * b * (hp - sp);
                c.qlp = (1.0 - powf(base_s, (b - 1.0) / b)) / (b - 1.0);
                c.q0 = c.qlp - d * lp * powf(base_s, -1.0 / b);
                c.qwp = (powf(base_h, (b - 1.0) / b) - 1.0) / (b - 1.0);
                c.q1 = c.qwp + d * (1.0 - hp) * powf(base_h, -1.0 / b);
                c.q = 1.0 / (c.q1 - c.q0);
                c.b1 = d * powf(base_s, -1.0 / b) * c.q;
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
                c.a4 = (c.qwp - c.q0 - d * hp * powf(base_h, -1.0 / b)) * c.q;
                c.b4 = d * powf(base_h, -1.0 / b) * c.q;
            } else if b == 0.0 {
                c.qlp = expf(-d * (sp - lp));
                c.q0 = c.qlp - d * lp * expf(-d * (sp - lp));
                c.qwp = 2.0 - expf(-d * (hp - sp));
                c.q1 = c.qwp + d * (1.0 - hp) * expf(-d * (hp - sp));
                c.q = 1.0 / (c.q1 - c.q0);
                c.a1 = 0.0;
                c.b1 = d * expf(-d * (sp - lp)) * c.q;
                c.a2 = -c.q0 * c.q;
                c.b2 = c.q;
                c.c2 = -d * sp;
                c.d2 = d;
                c.a3 = (2.0 - c.q0) * c.q;
                c.b3 = -c.q;
                c.c3 = d * sp;
                c.d3 = -d;
                c.a4 = (c.qwp - c.q0 - d * hp * expf(-d * (hp - sp))) * c.q;
                c.b4 = d * expf(-d * (hp - sp)) * c.q;
            } else {
                let base_s = 1.0 + d * b * (sp - lp);
                let base_h = 1.0 + d * b * (hp - sp);
                c.qlp = powf(base_s, -1.0 / b);
                c.q0 = c.qlp - d * lp * powf(base_s, -(1.0 + b) / b);
                c.qwp = 2.0 - powf(base_h, -1.0 / b);
                c.q1 = c.qwp + d * (1.0 - hp) * powf(base_h, -(1.0 + b) / b);
                c.q = 1.0 / (c.q1 - c.q0);
                c.b1 = d * powf(base_s, -(1.0 + b) / b) * c.q;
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
                c.a4 = (c.qwp - c.q0 - d * hp * powf(base_h, -(b + 1.0) / b)) * c.q;
                c.b4 = d * powf(base_h, -(b + 1.0) / b) * c.q;
            }
        }
        StretchType::PayneInverse => {
            let mut b = b_in;
            if b == -1.0 {
                c.qlp = -log1p_f32(d * (sp - lp));
                c.q0 = c.qlp - d * lp / (1.0 + d * (sp - lp));
                c.qwp = log1p_f32(d * (hp - sp));
                c.q1 = c.qwp + d * (1.0 - hp) / (1.0 + d * (hp - sp));
                c.q = 1.0 / (c.q1 - c.q0);
                c.lpt = (c.qlp - c.q0) * c.q;
                c.spt = c.q0 * c.q;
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
            } else if b < 0.0 {
                b = -b;
                let base_s = 1.0 + d * b * (sp - lp);
                let base_h = 1.0 + d * b * (hp - sp);
                c.qlp = (1.0 - powf(base_s, (b - 1.0) / b)) / (b - 1.0);
                c.q0 = c.qlp - d * lp * powf(base_s, -1.0 / b);
                c.qwp = (powf(base_h, (b - 1.0) / b) - 1.0) / (b - 1.0);
                c.q1 = c.qwp + d * (1.0 - hp) * powf(base_h, -1.0 / b);
                c.q = 1.0 / (c.q1 - c.q0);
                c.lpt = (c.qlp - c.q0) * c.q;
                c.spt = -c.q0 * c.q;
                c.hpt = (c.qwp - c.q0) * c.q;
                c.b1 = powf(base_s, 1.0 / b) / (c.q * d);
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
                c.a4 = (c.q0 - c.qwp) / (d * powf(base_h, -1.0 / b)) + hp;
                c.b4 = 1.0 / (d * powf(base_h, -1.0 / b) * c.q);
            } else if b == 0.0 {
                c.qlp = expf(-d * (sp - lp));
                c.q0 = c.qlp - d * lp * expf(-d * (sp - lp));
                c.qwp = 2.0 - expf(-d * (hp - sp));
                c.q1 = c.qwp + d * (1.0 - hp) * expf(-d * (hp - sp));
                c.q = 1.0 / (c.q1 - c.q0);
                c.lpt = (c.qlp - c.q0) * c.q;
                c.spt = (1.0 - c.q0) * c.q;
                c.hpt = (c.qwp - c.q0) * c.q;
                c.a1 = 0.0;
                c.b1 = 1.0 / (d * expf(-d * (sp - lp)) * c.q);
                c.a2 = sp;
                c.b2 = 1.0 / d;
                c.c2 = c.q0;
                c.d2 = 1.0 / c.q;
                c.a3 = sp;
                c.b3 = -1.0 / d;
                c.c3 = 2.0 - c.q0;
                c.d3 = -1.0 / c.q;
                c.a4 = (c.q0 - c.qwp) / (d * expf(-d * (hp - sp))) + hp;
                c.b4 = 1.0 / (d * expf(-d * (hp - sp)) * c.q);
            } else {
                let base_s = 1.0 + d * b * (sp - lp);
                let base_h = 1.0 + d * b * (hp - sp);
                c.qlp = powf(base_s, -1.0 / b);
                c.q0 = c.qlp - d * lp * powf(base_s, -(1.0 + b) / b);
                c.qwp = 2.0 - powf(base_h, -1.0 / b);
                c.q1 = c.qwp + d * (1.0 - hp) * powf(base_h, -(1.0 + b) / b);
                c.q = 1.0 / (c.q1 - c.q0);
                c.lpt = (c.qlp - c.q0) * c.q;
                c.spt = (1.0 - c.q0) * c.q;
                c.hpt = (c.qwp - c.q0) * c.q;
                c.b1 = 1.0 / (d * powf(base_s, -(1.0 + b) / b) * c.q);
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
                c.a4 = (c.q0 - c.qwp) / (d * powf(base_h, -(b + 1.0) / b)) + hp;
                c.b4 = 1.0 / (d * powf(base_h, -(b + 1.0) / b) * c.q);
            }
        }
        StretchType::Asinh | StretchType::InvAsinh => {
            let dxs = sp - lp;
            let dxh = hp - sp;
            let square_s = d * d * dxs * dxs + 1.0;
            let square_h = d * d * dxh * dxh + 1.0;
            c.qlp = -logf(d * dxs + square_s.sqrt());
            c.q0 = c.qlp - lp * d * powf(square_s, -0.5);
            c.qwp = logf(d * dxh + square_h.sqrt());
            c.q1 = c.qwp + (1.0 - hp) * d * powf(square_h, -0.5);
            c.q = 1.0 / (c.q1 - c.q0);
            c.a1 = 0.0;
            c.b1 = d * powf(square_s, -0.5) * c.q;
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
            c.a4 = (c.qwp - hp * d * powf(square_h, -0.5) - c.q0) * c.q;
            c.b4 = d * powf(square_h, -0.5) * c.q;
            if stretch == StretchType::InvAsinh {
                c.lpt = c.a1 + c.b1 * lp;
                let dx = sp - c.e2;
                let inner = c.c2 * dx + (c.d2 * dx * dx + 1.0).sqrt();
                c.spt = c.a2 + c.b2 * logf(inner);
                c.hpt = c.a4 + c.b4 * hp;
            }
        }
        StretchType::Linear => {}
    }
    c
}

/// glibc `log1pf`, as every other float function of the stretch (the system `log1pf` of Windows
/// rounds differently).
#[inline]
fn log1p_f32(value: f32) -> f32 {
    astrot_stats::platform::log1pf(value)
}

#[inline]
fn compute(value: f32, params: &GhtParams, coeffs: &Coeffs) -> f32 {
    if value == 0.0 {
        return 0.0;
    }
    let normalized = ((value - params.bp) / (1.0 - params.bp)).max(0.0);
    if params.stretch == StretchType::Linear || params.d == 0.0 {
        return normalized;
    }
    eval_tstar_curve(normalized, coeffs, params)
}

#[inline]
fn eval_tstar_curve(input: f32, c: &Coeffs, params: &GhtParams) -> f32 {
    let b = params.b;
    let (lp, sp, hp) = (params.lp, params.sp, params.hp);
    match params.stretch {
        StretchType::PayneNormal => {
            let (res1, res2) = if b == -1.0 {
                (c.a2 + c.b2 * logf(c.c2 + c.d2 * input), c.a3 + c.b3 * logf(c.c3 + c.d3 * input))
            } else if b != 0.0 && !b.is_nan() {
                (c.a2 + c.b2 * powf(c.c2 + c.d2 * input, c.e2), c.a3 + c.b3 * powf(c.c3 + c.d3 * input, c.e3))
            } else {
                (c.a2 + c.b2 * expf(c.c2 + c.d2 * input), c.a3 + c.b3 * expf(c.c3 + c.d3 * input))
            };
            if input < lp {
                c.b1 * input
            } else if input < sp {
                res1
            } else if input < hp {
                res2
            } else {
                c.a4 + c.b4 * input
            }
        }
        StretchType::PayneInverse => {
            let (res1, res2) = if b == -1.0 {
                (c.a2 + c.b2 * expf(c.c2 + c.d2 * input), c.a3 + c.b3 * expf(c.c3 + c.d3 * input))
            } else if b != 0.0 && !b.is_nan() {
                (c.a2 + c.b2 * powf(c.c2 + c.d2 * input, c.e2), c.a3 + c.b3 * powf(c.c3 + c.d3 * input, c.e3))
            } else {
                (c.a2 + c.b2 * logf(c.c2 + c.d2 * input), c.a3 + c.b3 * logf(c.c3 + c.d3 * input))
            };
            if input < c.lpt {
                c.b1 * input
            } else if input < c.spt {
                res1
            } else if input < c.hpt {
                res2
            } else {
                c.a4 + c.b4 * input
            }
        }
        StretchType::Asinh => {
            let dx2 = input - c.e2;
            let val1 = c.c2 * dx2 + (c.d2 * dx2 * dx2 + 1.0).sqrt();
            let res1 = c.a2 + c.b2 * logf(val1);
            let dx3 = input - c.e3;
            let val2 = c.c3 * dx3 + (c.d3 * dx3 * dx3 + 1.0).sqrt();
            let res2 = c.a3 + c.b3 * logf(val2);
            if input < lp {
                c.a1 + c.b1 * input
            } else if input < sp {
                res1
            } else if input < hp {
                res2
            } else {
                c.a4 + c.b4 * input
            }
        }
        StretchType::InvAsinh => {
            let exp1 = expf((c.a2 - input) / c.b2);
            let res1 = c.e2 - (exp1 - (1.0 / exp1)) / (2.0 * c.c2);
            let exp2 = expf((c.a3 - input) / c.b3);
            let res2 = c.e3 - (exp2 - (1.0 / exp2)) / (2.0 * c.c3);
            if input < c.lpt {
                (input - c.a1) / c.b1
            } else if input < c.spt {
                res1
            } else if input < c.hpt {
                res2
            } else {
                (input - c.a4) / c.b4
            }
        }
        StretchType::Linear => input,
    }
}

/// C++ `std::max(0.0f, std::min(1.0f, value))` in `ImageBuffer::applyGHS`.
#[inline]
fn clamp_unit(value: f32) -> f32 {
    value.min(1.0).max(0.0)
}

/// Evaluate TStar GHS transfer curve at one input value.
///
/// This is the single-sample form of the GHS dialog curve: the black point is applied,
/// the coefficients are set up, and the piecewise curve is evaluated. Used by the
/// histogram and clipping diagnostic commands to draw the transfer curve and to predict
/// the clipping behaviour of the dialog parameters before they are applied.
pub fn evaluate_curve(params: &crate::ght::GhtParams, value: f32) -> f32 {
    let mut curve = *params;
    if params.stretch != crate::ght::StretchType::Linear && params.bp > 0.0 {
        let denominator = 1.0 - params.bp;
        if denominator > 1e-6 {
            let inv = 1.0 / denominator;
            curve.sp = (params.sp - params.bp) * inv;
            curve.lp = (params.lp - params.bp) * inv;
            curve.hp = (params.hp - params.bp) * inv;
        }
    }
    let coeffs = setup_tstar_curve(curve.b, curve.d, curve.lp, curve.sp, curve.hp, curve.stretch);
    compute(clamp_unit(value), &curve, &coeffs)
}

#[inline]
fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let maximum = r.max(g).max(b);
    let minimum = r.min(g).min(b);
    let range = maximum - minimum;
    let lightness = (minimum + maximum) / 2.0;
    if range == 0.0 {
        return (0.0, 0.0, lightness);
    }
    let saturation = if lightness <= 0.5 { range / (maximum + minimum) } else { range / (2.0 - maximum - minimum) };
    let r2 = (maximum - r) / range;
    let g2 = (maximum - g) / range;
    let b2 = (maximum - b) / range;
    let hr = if r == maximum { if g == minimum { 5.0 + b2 } else { 1.0 - g2 } } else { 0.0 };
    let hg = if g == maximum { if b == minimum { 1.0 + r2 } else { 3.0 - b2 } } else { 0.0 };
    let hb = if b == maximum { if r == minimum { 3.0 + g2 } else { 5.0 - r2 } } else { 0.0 };
    ((hr + hg + hb) / 6.0, saturation, lightness)
}

#[inline]
fn hsl_to_rgb(mut hue: f32, saturation: f32, lightness: f32) -> (f32, f32, f32) {
    hue %= 1.0;
    if hue < 0.0 {
        hue += 1.0;
    }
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
    let red = if sextant == 0 || sextant == 5 {
        value
    } else if sextant == 2 || sextant == 3 {
        minimum
    } else if sextant == 4 {
        middle1
    } else {
        middle2
    };
    let green = if sextant == 1 || sextant == 2 {
        value
    } else if sextant == 4 || sextant == 5 {
        minimum
    } else if sextant == 0 {
        middle1
    } else {
        middle2
    };
    let blue = if sextant == 3 || sextant == 4 {
        value
    } else if sextant == 0 || sextant == 1 {
        minimum
    } else if sextant == 2 {
        middle1
    } else {
        middle2
    };
    (red, green, blue)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn nonzero_black_point_is_applied_to_the_tstar_ghs_curve() {
        let params = GhtParams {
            d: 4.0,
            b: 0.0,
            sp: 0.45,
            lp: 0.05,
            hp: 0.95,
            bp: 0.1,
            colour: ColourModel::Independent,
            clip: ClipMode::Clip,
            ..GhtParams::default()
        };
        let mut image = Image::from_planar(4, 1, 1, vec![0.0, 0.05, 0.1, 1.0]).unwrap();
        apply(&mut image, &params).unwrap();
        assert_eq!(image.data()[0], 0.0); // applyGHS short-circuits an original black sample.
        assert!((image.data()[1] - 0.0026330575).abs() < 1e-7);
        assert!((image.data()[2] - 0.0026330575).abs() < 1e-7);
        assert!((image.data()[3] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn saturation_mode_stretches_hsl_saturation_and_ignores_channel_toggles() {
        let params = GhtParams {
            d: 3.0,
            b: 0.0,
            sp: 0.25,
            lp: 0.0,
            hp: 1.0,
            colour: ColourModel::Saturation,
            clip: ClipMode::Clip,
            channels: crate::ChannelMask([false, true, false]),
            ..GhtParams::default()
        };
        let mut image = Image::from_planar(1, 1, 3, vec![0.8, 0.2, 0.1]).unwrap();
        apply(&mut image, &params).unwrap();
        assert_ne!(image.data()[0], 0.8);
        assert_ne!(image.data()[2], 0.1);
    }

    #[test]
    fn parallel_ghs_dialog_matches_single_pixel_path_bit_for_bit() {
        let (w, h) = (200usize, 100usize);
        let np = w * h;
        let mut data = vec![0.0f32; np * 3];
        for i in 0..np {
            data[i] = ((i * 37) % 1000) as f32 * 0.0009;
            data[np + i] = ((i * 53 + 17) % 1000) as f32 * 0.0009;
            data[2 * np + i] = ((i * 71 + 41) % 1000) as f32 * 0.0009;
        }
        let cases = [
            (ColourModel::Independent, ClipMode::Clip),
            (ColourModel::Saturation, ClipMode::Clip),
            (ColourModel::HumanLuminance, ClipMode::Clip),
            (ColourModel::HumanLuminance, ClipMode::RgbBlend),
            (ColourModel::EvenLuminance, ClipMode::Rescale),
        ];
        for (colour, clip) in cases {
            let params = GhtParams { d: 2.5, b: 1.5, sp: 0.2, lp: 0.05, hp: 0.9, bp: 0.02, colour, clip, ..GhtParams::default() };
            let mut large = Image::from_planar(w, h, 3, data.clone()).unwrap();
            apply(&mut large, &params).unwrap();
            for sample in [0usize, 17, 16383, 16384, np - 1] {
                let mut single = Image::from_planar(1, 1, 3, vec![data[sample], data[np + sample], data[2 * np + sample]]).unwrap();
                apply(&mut single, &params).unwrap();
                for ch in 0..3 {
                    assert_eq!(
                        large.data()[ch * np + sample].to_bits(),
                        single.data()[ch].to_bits(),
                        "mismatch for {colour:?}/{clip:?} sample={sample} ch={ch}"
                    );
                }
            }
        }
    }
}
