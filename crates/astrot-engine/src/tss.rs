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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};

/// A TStar option `--name=value` or `--flag`.
fn tss_opt<'a>(words: &'a [String], name: &str) -> Option<&'a str> {
    words.iter().find_map(|w| {
        let rest = w.strip_prefix("--")?;
        if rest == name { Some("") } else { rest.strip_prefix(name).and_then(|r| r.strip_prefix('=')) }
    })
}

fn positionals(words: &[String]) -> Vec<&str> {
    words.iter().skip(1).filter(|w| !w.starts_with('-')).map(String::as_str).collect()
}

/// True when the line uses TStar's double-dash options.
pub fn is_tss_line(words: &[String]) -> bool {
    words.iter().skip(1).any(|w| w.starts_with("--") && w.len() > 2)
}

/// `parseRejection` to the engine's rejection letter.
fn rejection(s: &str) -> &'static str {
    match s.to_ascii_lowercase().as_str() {
        "none" => "n",
        "percentile" | "perc" => "p",
        "sigma" => "s",
        "mad" => "a",
        "sigmedian" => "m",
        "linear" | "linfit" => "l",
        "gesdt" => "g",
        _ => "w",
    }
}

fn translate_stack(words: &[String]) -> Result<Vec<String>> {
    let pos = positionals(words);
    let Some(prefix) = pos.first() else {
        return Err(Error::param("stack", "AstroT stack without a prefix needs a current sequence: give the sequence name"));
    };
    let method = pos.get(1).copied().or(tss_opt(words, "method")).unwrap_or("mean").to_ascii_lowercase();
    let rej = pos.get(2).copied().or(tss_opt(words, "rejection")).unwrap_or("none");
    let (lo, hi) = if let Some(r) = tss_opt(words, "rej") {
        let parts: Vec<&str> = r.split(' ').filter(|p| !p.is_empty()).collect();
        match parts.as_slice() {
            [a, b, ..] => (a.to_string(), b.to_string()),
            [a] => (a.to_string(), a.to_string()),
            [] => ("3".into(), "3".into()),
        }
    } else if pos.len() >= 5 {
        (pos[3].to_string(), pos[4].to_string())
    } else {
        ("3".into(), "3".into())
    };
    let mut out = vec!["stack".to_string(), prefix.to_string()];
    match method.as_str() {
        "sum" => out.push("sum".into()),
        "median" => out.push("med".into()),
        "max" => out.push("max".into()),
        "min" => out.push("min".into()),
        "mosaic" => {
            // TStar `Method::Mosaic` (`StackingEngine::stackMosaic`): weighted accumulation
            // on the union canvas with overlap handling, which is the engine's stack with
            // `-maximize -overlap_norm`; TStar form never applies rejection here.
            out.push("-maximize".into());
            out.push("-overlap_norm".into());
        }
        _ => {
            out.push("rej".into());
            out.push(rejection(rej).into());
            out.push(lo);
            out.push(hi);
        }
    }
    let averaging = !matches!(method.as_str(), "sum" | "max" | "min");
    if averaging {
        match tss_opt(words, "norm").unwrap_or("addscale").to_ascii_lowercase().as_str() {
            "none" | "nonorm" => out.push("-nonorm".into()),
            "add" | "additive" => out.push("-norm=add".into()),
            "mul" | "multiplicative" => out.push("-norm=mul".into()),
            "mulscale" => out.push("-norm=mulscale".into()),
            _ => out.push("-norm=addscale".into()),
        }
    }
    // TStar's stackMosaic blends with its own weight map; the weighting option is not applied.
    if method != "median" && method != "mosaic" && averaging {
        match tss_opt(words, "weighting").unwrap_or("noise").to_ascii_lowercase().as_str() {
            "noise" => out.push("-weight=noise".into()),
            "fwhm" | "wfwhm" => out.push("-weight=wfwhm".into()),
            "stars" => out.push("-weight=nbstars".into()),
            // TStar `WeightingType::Quality` / `Roundness` (src/stacking/Weighting.cpp),
            // ported as engine weightings for this translation.
            "quality" => out.push("-weight=quality".into()),
            "roundness" => out.push("-weight=roundness".into()),
            _ => {}
        }
    }
    if tss_opt(words, "output_norm").is_some() {
        out.push("-output_norm".into());
    }
    if tss_opt(words, "rgb_equal").is_some() {
        out.push("-rgb_equal".into());
    }
    if tss_opt(words, "32b").is_some() || tss_opt(words, "32bits").is_some() {
        out.push("-32b".into());
    }
    if let Some(o) = tss_opt(words, "out").filter(|o| !o.is_empty()) {
        out.push(format!("-out={o}"));
    }
    Ok(out)
}

/// TStar `debayer [prefix] [--pattern=<RGGB|BGGR|GBRG|GRBG|AUTO>] [--algo=<bilinear|vng|superpixel|rcd|ahd>]`
/// (default `vng`, as `cmdDebayer`): on the current image, or on the sequence of files matching
/// `prefix` (whose results become the `deb_<prefix>` sequence). Every algorithm is served by
/// the engine's demosaicers except `superpixel`, TStar's own 2x2 binning, which the engine does
/// not have (DEB-004).
fn translate_debayer(words: &[String], first: &str) -> Result<Vec<String>> {
    let algo = tss_opt(words, "algo").unwrap_or("vng").to_ascii_lowercase();
    let method = match algo.as_str() {
        // TStar's `bilinear`, `vng`, `rcd` and `ahd` are its own implementations, and the
        // demosaicing kernel names the same four methods. `superpixel` has no counterpart in the
        // engine, so it is TStar's own algorithm, implemented in astrot-demosaic.
        "bilinear" | "vng" | "rcd" | "ahd" | "superpixel" => algo.clone(),
        other => return Err(Error::param("debayer", format!("unknown AstroT debayer algorithm {other}"))),
    };
    let pattern = tss_opt(words, "pattern").filter(|p| !p.is_empty()).unwrap_or("auto").to_ascii_uppercase();
    let pattern = if pattern == "AUTO" { "auto".to_string() } else { pattern };
    let mut out = Vec::new();
    // TStar's batch form: a leading bare word is the prefix of the files to demosaic.
    out.push("debayer".to_string());
    if !first.is_empty() {
        out.push(first.to_string());
    }
    out.push(format!("-pattern={pattern}"));
    out.push(format!("-method={method}"));
    Ok(out)
}

fn with_opts(cmd: &str, first: &str, words: &[String], map: &[(&str, &str)]) -> Vec<String> {
    let mut out = vec![cmd.to_string(), first.to_string()];
    for (t, s) in map {
        if let Some(v) = tss_opt(words, t) {
            out.push(if v.is_empty() { (*s).to_string() } else { format!("{s}={v}") });
        }
    }
    // single-dash the engine options given on a TStar line are passed through
    out.extend(words.iter().skip(1).filter(|w| w.starts_with('-') && !w.starts_with("--")).cloned());
    out
}

/// TStar `mosaic [prefix] [--out=<name>]` (`cmdMosaic` rewrites itself to a `stack` call with
/// method `mosaic`).
fn translate_mosaic(words: &[String]) -> Result<Vec<String>> {
    let pos = positionals(words);
    let mut v = vec!["stack".to_string()];
    match pos.first() {
        Some(p) => v.push((*p).to_string()),
        None => return Err(Error::param("mosaic", "AstroT mosaic without a prefix needs a current sequence: give the sequence name")),
    }
    v.push("mosaic".into());
    v.extend(words.iter().skip(1).filter(|w| w.starts_with("--")).cloned());
    translate_stack(&v)
}

/// Translates one TSS line to the engine command lines (one TStar command can need several the engine
/// lines). `None` when the line is not a TStar-specific form.
pub fn translate(words: &[String], force: bool) -> Result<Option<Vec<Vec<String>>>> {
    let Some(cmd) = words.first() else { return Ok(None) };
    if !force && !is_tss_line(words) {
        return Ok(None);
    }
    let pos = positionals(words);
    let first = pos.first().copied().unwrap_or("");
    let lines = match cmd.to_ascii_lowercase().as_str() {
        "stack" if is_tss_line(words) || force => vec![translate_stack(words)?],
        "mosaic" => vec![translate_mosaic(words)?],
        // TStar `cmdSeqExtract` (StackingCommands.cpp): the prefix matches FITS files directly,
        // not a sequence, so the TSS form converts just those files to a sequence first and
        // then runs the engine extract, whose `Ha_` / `OIII_` output names TStar also uses.
        "seqextract_ha" | "seqextract_haoiii" if !first.is_empty() => {
            if tss_opt(words, "pattern").is_some() {
                return Err(Error::param(
                    "seqextract_Ha",
                    "--pattern is not needed: the engine reads the Bayer pattern from the FITS headers of the sequence",
                ));
            }
            let upper = pos.first().copied().unwrap_or("").to_string();
            let mut extract =
                vec![(if cmd.eq_ignore_ascii_case("seqextract_ha") { "seqextract_Ha" } else { "seqextract_HaOIII" }).to_string(), upper];
            if tss_opt(words, "upscale").is_some() && cmd.eq_ignore_ascii_case("seqextract_ha") {
                extract.push("-upscale".into());
            }
            vec![with_opts("convert", first, words, &[]), extract]
        }
        "register" => {
            let mut l = with_opts("register", first, words, &[("drizzle", "-drizzle")]);
            if tss_opt(words, "norotation").is_some() {
                l.push("-transf=shift".into());
            }
            vec![l]
        }
        "calibrate" => vec![with_opts("calibrate", first, words, &[("bias", "-bias"), ("dark", "-dark"), ("flat", "-flat")])],
        "convert" => vec![with_opts("convert", first, words, &[("out", "-out"), ("debayer", "-debayer")])],
        "link" => vec![with_opts("link", first, words, &[("out", "-out")])],
        "debayer" => vec![translate_debayer(words, first)?],
        "seqapplyreg" => {
            let mut l = with_opts("seqapplyreg", first, words, &[("prefix", "-prefix")]);
            if let Some(f) = tss_opt(words, "framing") {
                l.push(format!("-framing={}", if f.eq_ignore_ascii_case("ref") { "current" } else { f }));
            }
            vec![l]
        }
        "background" | "seqsubsky" if is_tss_line(words) || cmd.eq_ignore_ascii_case("background") => {
            if tss_opt(words, "div").is_some() || tss_opt(words, "division").is_some() {
                return Err(Error::unsupported(
                    "background",
                    "the division correction is not available in the Pipeline engine (subtraction only)",
                ));
            }
            let degree = tss_opt(words, "degree").map(str::to_string).or_else(|| pos.get(1).map(|s| s.to_string())).unwrap_or("2".into());
            let model = if degree == "0" { "-rbf".to_string() } else { degree };
            let mut l = if first.is_empty() {
                vec!["subsky".to_string(), model.clone()]
            } else {
                vec!["seqsubsky".into(), first.into(), model.clone()]
            };
            l.push(format!("-tolerance={}", tss_opt(words, "tolerance").unwrap_or("3.0")));
            if model == "-rbf" {
                l.push(format!("-smooth={}", tss_opt(words, "smoothing").unwrap_or("0.5")));
            }
            vec![l]
        }
        // TStar thresholds work on float values and replace out-of-range pixels with 0 or 1
        // instead of clamping them (`StackingCommands::cmdThreshold`); the marker option makes
        // the shared command follow that behaviour.
        "threshlo" | "threshhi" | "thresh" => {
            if !(is_tss_line(words) || force) {
                return Ok(None);
            }
            let mut l = vec![cmd.clone(), "-tss".into()];
            l.extend(words.iter().skip(1).filter(|w| !w.starts_with("--")).cloned());
            vec![l]
        }
        _ => return Ok(None),
    };
    Ok(Some(lines))
}

#[cfg(test)]
mod tests {
    use super::translate;

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    fn t(s: &str) -> Vec<Vec<String>> {
        translate(&w(s), true).ok().flatten().unwrap_or_default()
    }

    #[test]
    fn stack_forms() {
        assert_eq!(
            t("stack r_light mean sigma 2.5 3 --out=result"),
            vec![w("stack r_light rej s 2.5 3 -norm=addscale -weight=noise -out=result")]
        );
        assert_eq!(t("stack r_light median --norm=none"), vec![w("stack r_light med -nonorm")]);
        assert_eq!(t("stack r_light sum"), vec![w("stack r_light sum")]);
        assert_eq!(
            t("stack r_light --rejection=winsor --rej=3 4 --weighting=none --32b"),
            vec![w("stack r_light rej w 3 3 -norm=addscale -32b")]
        );
        // TStar quality weighting (Weighting.cpp `Quality`) maps to the ported engine weighting.
        assert_eq!(t("stack r_light --weighting=quality"), vec![w("stack r_light rej n 3 3 -norm=addscale -weight=quality")]);
        assert_eq!(t("stack r_light --weighting=roundness"), vec![w("stack r_light rej n 3 3 -norm=addscale -weight=roundness")]);
        // TStar `Method::Mosaic`: union canvas with overlap handling, no rejection, no
        // weighting option; `mosaic` rewrites itself to the same call (cmdMosaic).
        assert_eq!(t("stack r_light mosaic"), vec![w("stack r_light -maximize -overlap_norm -norm=addscale")]);
        assert_eq!(
            t("mosaic r_light --norm=none --out=mosaic_result"),
            vec![w("stack r_light -maximize -overlap_norm -nonorm -out=mosaic_result")]
        );
        // TStar `cmdSeqExtract`: prefix-matched files become a sequence first, then the engine
        // extract runs with the same output prefixes TStar writes (`Ha_`, `OIII_`).
        let m = |s: &str| translate(&w(s), true).unwrap().unwrap();
        assert_eq!(m("seqextract_Ha osc"), vec![w("convert osc"), w("seqextract_Ha osc")]);
        assert_eq!(m("seqextract_Ha osc --upscale"), vec![w("convert osc"), w("seqextract_Ha osc -upscale")]);
        assert_eq!(m("seqextract_HaOIII osc"), vec![w("convert osc"), w("seqextract_HaOIII osc")]);
        assert!(translate(&w("seqextract_Ha osc --pattern=RGGB"), true).is_err(), "the header-driven engine honours no pattern override");
    }

    #[test]
    fn preprocessing_forms() {
        assert_eq!(t("register pp_light --norotation"), vec![w("register pp_light -transf=shift")]);
        assert_eq!(t("calibrate light --bias=mb --dark=md --flat=mf"), vec![w("calibrate light -bias=mb -dark=md -flat=mf")]);
        assert_eq!(t("convert light --out=conv --debayer"), vec![w("convert light -out=conv -debayer")]);
        assert_eq!(t("debayer --pattern=rggb"), vec![w("debayer -pattern=RGGB -method=vng")]);
        assert_eq!(t("debayer --algo=bilinear --pattern=auto"), vec![w("debayer -pattern=auto -method=bilinear")]);
        // super-pixel has no counterpart in the engine: TStar's own algorithm (DEB-004).
        assert_eq!(t("debayer --algo=superpixel"), vec![w("debayer -pattern=auto -method=superpixel")]);
        assert!(t("debayer --algo=amaze").is_empty());
        // Batch form: the prefix becomes the sequence argument of the debayer command.
        assert_eq!(t("debayer light_ --algo=superpixel"), vec![w("debayer light_ -pattern=auto -method=superpixel")]);
        assert_eq!(t("debayer pp_light_ --pattern=GRBG --algo=rcd"), vec![w("debayer pp_light_ -pattern=GRBG -method=rcd")]);
        assert_eq!(t("link light --out=lnk"), vec![w("link light -out=lnk")]);
        assert_eq!(
            t("seqapplyreg r_light --prefix=a_ --framing=ref -filter-round=80%"),
            vec![w("seqapplyreg r_light -prefix=a_ -filter-round=80% -framing=current")]
        );
        assert_eq!(t("background --degree=3"), vec![w("subsky 3 -tolerance=3.0")]);
        assert_eq!(t("background pp_light --degree=0 --smoothing=0.7"), vec![w("seqsubsky pp_light -rbf -tolerance=3.0 -smooth=0.7")]);
        assert!(translate(&w("background --div"), true).is_err());
    }

    #[test]
    fn plan_lines_are_untouched() {
        assert_eq!(translate(&w("register pp_light -2pass"), false).ok().flatten(), None);
        assert_eq!(translate(&w("stack r_light rej 3 3 -norm=addscale"), false).ok().flatten(), None);
    }
}
