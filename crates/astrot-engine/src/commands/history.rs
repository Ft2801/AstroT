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
// -----------------------------------------------------------------------------

//! The HISTORY lines the engine's commands append to `gfit.history` (`core/command.c` and the
//! filters), which the saved FITS file carries. Commands that write their own line in their
//! executor are not listed here.

use serde_json::Value;

fn f(p: &Value, k: &str) -> f64 {
    p.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn s<'a>(p: &'a Value, k: &str) -> &'a str {
    p.get(k).and_then(Value::as_str).unwrap_or("")
}

fn b(p: &Value, k: &str) -> bool {
    p.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// `snprintf(log, 89, ...)`: at most 88 characters.
fn cut88(mut t: String) -> String {
    t.truncate(88);
    t
}

/// The lines `canon` appends for the parameters `p`; `before` is the image size before the
/// command ran.
pub(crate) fn lines(canon: &str, p: &Value, before: Option<(usize, usize)>) -> Vec<String> {
    let one = |t: String| vec![t];
    match canon {
        "gauss" => one(format!("Gaussian filtering, sigma: {:.2}", f(p, "sigma"))),
        "unsharp" => one(format!("Unsharp filtering, sigma: {:.2}, coefficient: {:.2}", f(p, "sigma"), f(p, "amount"))),
        "epf" if p.get("guideimage").is_some_and(|g| !g.is_null()) || b(p, "guided") => {
            one(format!("Guided filtering, d: {:.2}, sigma: {:.2}, modulation: {:.2}", f(p, "d"), f(p, "sigma_col"), f(p, "modulation")))
        }
        "epf" => one(format!(
            "Bilateral filtering, d: {:.2}, sigma(color): {:.2}, sigma(spatial): {:.2}, modulation: {:.2}",
            f(p, "d"),
            f(p, "sigma_col"),
            f(p, "sigma_space"),
            f(p, "modulation")
        )),
        "ccm" => {
            let m = |r: usize, c: usize| p.get("matrix").and_then(|m| m.get(r)).and_then(|r| r.get(c)).and_then(Value::as_f64).unwrap_or(0.0);
            vec![
                "Color correction matrix applied:".into(),
                cut88(format!(
                    "[ [{:.4} {:.4} {:.4} ] [{:.4} {:.4} {:.4}] [{:.4} {:.4} {:.4} ] ]",
                    m(0, 0),
                    m(0, 1),
                    m(0, 2),
                    m(1, 0),
                    m(1, 1),
                    m(1, 2),
                    m(2, 0),
                    m(2, 1),
                    m(2, 2)
                )),
                cut88(format!("Power: {:.4}", f(p, "power"))),
            ]
        }
        "crop" if p.get("w").is_some() => one(format!(
            "Crop (x={}, y={}, w={}, h={})",
            f(p, "x") as i64,
            f(p, "y") as i64,
            f(p, "w") as i64,
            f(p, "h") as i64
        )),
        "ght" | "invght" | "modasinh" | "invmodasinh" | "linstretch" => {
            let (sp, d, bb, lp, hp) = (f(p, "sp"), f(p, "d"), f(p, "b"), f(p, "lp"), f(p, "hp"));
            one(match s(p, "stretch") {
                "PayneInverse" => format!("Inverse GHS (pivot: {sp:.3}, amount: {d:.2}, local: {bb:.1} [{lp:.2}, {hp:.2}])"),
                "Asinh" => format!("GHS asinh (pivot: {sp:.3}, amount: {d:.2} [{lp:.2}, {hp:.2}])"),
                "InvAsinh" => format!("GHS inverse asinh (pivot: {sp:.3}, amount: {d:.2} [{lp:.2}, {hp:.2}])"),
                "Linear" => format!("GHS BP shift (new BP: {:.3})", f(p, "bp")),
                _ => format!("GHS (pivot: {sp:.3}, amount: {d:.2}, local: {bb:.1} [{lp:.2}, {hp:.2}])"),
            })
        }
        "asinh" => one(format!(
            "Asinh stretch (amount: {:.1}, offset: {:.1}, human: {})",
            f(p, "beta"),
            f(p, "offset"),
            if b(p, "human_luminance") { "yes" } else { "no" }
        )),
        "mtf" | "invmtf" => one(format!(
            "{} transfer ({:.3}, {:.4}, {:.3})",
            if canon == "invmtf" { "Inverse midtones" } else { "Midtones" },
            f(p, "shadows"),
            f(p, "midtones"),
            f(p, "highlights")
        )),
        "autostretch" => one(format!(
            "Autostretch (shadows: {:.2}, target bg: {:.2}, {})",
            f(p, "shadows_clip"),
            f(p, "target_bg"),
            if b(p, "linked") { "linked" } else { "unlinked" }
        )),
        "resample" => {
            let Some((w, h)) = before else { return Vec::new() };
            let interp = s(p, "interp");
            let name = match interp {
                "Nearest" => "Nearest-Neighbor",
                "Bilinear" => "Bilinear",
                "Area" => "Pixel Area Relation",
                "Bicubic" => "Bicubic",
                _ => "Lanczos4",
            };
            let clamped = matches!(interp, "Lanczos4" | "Bicubic") && b(p, "clamp");
            one(format!("Resampled from {w} x {h}, {name} interp{}", if clamped { ", clamped" } else { "" }))
        }
        "neg" if matches!(s(p, "mode"), "" | "Subtractive") => one("Image made negative".into()),
        "scnr" => {
            let (name, masked) = match s(p, "method") {
                "MaximumNeutral" => ("maximum neutral", false),
                "MaximumMask" => ("maximum mask", true),
                "AdditiveMask" => ("additive mask", true),
                _ => ("average neutral", false),
            };
            let amount = if masked { format!("amount {:.2}, ", f(p, "amount")) } else { String::new() };
            one(format!("SCNR green removal ({name}, {amount}{}preserving lightness)", if b(p, "preserve") { "" } else { "not " }))
        }
        "binxy" => one(format!("Binned x{} ({})", f(p, "factor") as i64, if b(p, "sum") { "sum" } else { "mean" })),
        "ddp" => one(format!("DDP stretch, threshold: {:.2}, multiplier: {:.2}, sigma: {:.1}", f(p, "level"), f(p, "coeff"), f(p, "sigma"))),
        "saturation" if s(p, "mode") == "Pipeline" => {
            one(format!("Color saturation {}%, threshold {:.2}", (f(p, "amount") * 100.0).round() as i64, f(p, "bgfactor")))
        }
        "mirror" if s(p, "axis") == "x" && !b(p, "bottomup") => one("TOP-DOWN mirror".into()),
        "mirror" if s(p, "axis") == "y" => one("Left-right mirror".into()),
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lines_follow_the_reference_formats() {
        let mtf = json!({"shadows": 0.019999999552965164, "midtones": 0.20000000298023224, "highlights": 0.949999988079071});
        assert_eq!(lines("mtf", &mtf, None), ["Midtones transfer (0.020, 0.2000, 0.950)"]);
        let ght = json!({"stretch": "PayneNormal", "sp": 0.1, "d": 6.389056205749512, "b": 0.0, "lp": 0.0, "hp": 1.0});
        assert_eq!(lines("ght", &ght, None), ["GHS (pivot: 0.100, amount: 6.39, local: 0.0 [0.00, 1.00])"]);
        let rs = json!({"interp": "Lanczos4", "clamp": true});
        assert_eq!(lines("resample", &rs, Some((320, 240))), ["Resampled from 320 x 240, Lanczos4 interp, clamped"]);
        assert!(lines("stat", &json!({}), None).is_empty());
    }
}
