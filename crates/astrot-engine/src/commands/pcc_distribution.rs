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

use std::fmt::Write as _;

use astrot_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DistributionParams {
    dist: String,
    out: String,
}

const USAGE: &str = "pcc_distribution -dist=file.csv [-out=file.svg]";

fn parse(args: &[String]) -> Result<Value> {
    let mut p = DistributionParams { dist: String::new(), out: String::new() };
    for a in args {
        if !a.starts_with('-') {
            return Err(words::usage_err(USAGE));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "dist" => p.dist = words::opt(args, "dist").unwrap_or("").to_string(),
            "out" => p.out = words::opt(args, "out").unwrap_or("").to_string(),
            _ => return Err(Error::param("pcc_distribution", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if p.dist.is_empty() {
        return Err(words::usage_err(USAGE));
    }
    if p.out.is_empty() {
        p.out = "pcc_distribution.svg".into();
    }
    ser(&p)
}

/// One star of the calibration: the panel it belongs to, the colour ratio the catalogue
/// predicts, the one the frame measures, and the fitted line of the whole panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalibrationPoint {
    /// `RG` or `BG`.
    pub panel: String,
    /// The expected colour ratio, from the catalogue.
    pub cat: f64,
    /// The measured colour ratio, from the frame.
    pub img: f64,
    /// The slope of the fit of the panel.
    pub slope: f64,
    /// The intercept of the fit of the panel.
    pub intercept: f64,
}

/// The points of a distribution written by `pcc -dist=`.
///
/// The dialog of TStar keeps these pairs in memory and draws them; AstroT reads them back from
/// the file the command writes, so the window shows the same numbers a script would.
pub fn read_distribution(path: &std::path::Path) -> Result<Vec<CalibrationPoint>> {
    let text = std::fs::read_to_string(path)
        .map_err(|err| Error::param("pcc_distribution", format!("could not read {}: {err}", path.display())))?;
    read_csv(&text)
}

/// The pairs of a distribution held as text, the form the last calibration leaves in the engine.
pub fn parse_distribution(text: &str) -> Result<Vec<CalibrationPoint>> {
    read_csv(text)
}

fn read_csv(text: &str) -> Result<Vec<CalibrationPoint>> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#'));
    let header = lines.next().ok_or_else(|| Error::param("pcc_distribution", "the file is empty"))?;
    let cols: Vec<String> = header.split(',').map(|c| c.trim().to_ascii_lowercase()).collect();
    let at = |name: &str| cols.iter().position(|c| c == name);
    let (Some(panel), Some(cat), Some(img), Some(slope), Some(intercept)) =
        (at("panel"), at("cat"), at("img"), at("slope"), at("intercept"))
    else {
        return Err(Error::param("pcc_distribution", "the header must be panel,cat,img,slope,intercept"));
    };
    let mut out = Vec::new();
    for (number, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let get = |i: usize| fields.get(i).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        let (Some(c), Some(m), Some(s), Some(b)) = (get(cat), get(img), get(slope), get(intercept)) else {
            return Err(Error::param("pcc_distribution", format!("line {} is not a number row", number + 2)));
        };
        let name = fields.get(panel).copied().unwrap_or("").to_ascii_uppercase();
        if name != "RG" && name != "BG" {
            return Err(Error::param("pcc_distribution", format!("line {} is neither the RG nor the BG panel", number + 2)));
        }
        out.push(CalibrationPoint { panel: name, cat: c, img: m, slope: s, intercept: b });
    }
    Ok(out)
}

/// One panel of the reference: 400 x 400 pixels, a 40 pixel margin, 10 % padding, five
/// divisions, 3 pixel points and the fit as a dashed black line.
fn panel(points: &[CalibrationPoint], title: &str, x0: f64, colour: &str) -> String {
    let (min_x, max_x) = points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.cat), hi.max(p.cat)));
    let (min_y, max_y) = points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.img), hi.max(p.img)));
    let pad_x = if max_x > min_x { (max_x - min_x) * 0.1 } else { 0.1 };
    let pad_y = if max_y > min_y { (max_y - min_y) * 0.1 } else { 0.1 };
    let (min_x, max_x, min_y, max_y) = (min_x - pad_x, max_x + pad_x, min_y - pad_y, max_y + pad_y);
    let plot = 400.0 - 2.0 * 40.0;
    let map_x = |v: f64| x0 + 40.0 + (v - min_x) / (max_x - min_x) * plot;
    let map_y = |v: f64| 400.0 - 40.0 - (v - min_y) / (max_y - min_y) * plot;
    let mut svg = String::new();
    let _ = write!(svg, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"800\" height=\"400\">");
    let _ = write!(svg, "<rect x=\"{x0}\" y=\"0\" width=\"400\" height=\"400\" fill=\"white\" stroke=\"none\"/>");
    let _ = write!(svg, "<line x1=\"{x0}\" y1=\"0\" x2=\"{x0}\" y2=\"400\" stroke=\"gray\"/>");
    let _ = write!(svg, "<rect x=\"{}\" y=\"40\" width=\"{plot}\" height=\"{plot}\" fill=\"none\" stroke=\"black\"/>", x0 + 40.0);
    let _ = write!(
        svg,
        "<text x=\"{}\" y=\"24\" font-family=\"sans-serif\" font-size=\"13\" text-anchor=\"middle\">{title}</text>",
        x0 + 200.0
    );
    for i in 1..5 {
        let fx = x0 + 40.0 + plot * i as f64 / 5.0;
        let fy = 40.0 + plot * i as f64 / 5.0;
        let _ = write!(svg, "<line x1=\"{fx:.2}\" y1=\"40\" x2=\"{fx:.2}\" y2=\"360\" stroke=\"#dcdcdc\"/>");
        let _ = write!(svg, "<line x1=\"{}\" y1=\"{fy:.2}\" x2=\"{}\" y2=\"{fy:.2}\" stroke=\"#dcdcdc\"/>", x0 + 40.0, x0 + 360.0);
    }
    for p in points {
        let _ = write!(svg, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"3\" fill=\"{colour}\"/>", map_x(p.cat), map_y(p.img));
    }
    if let Some(first) = points.first() {
        let (y1, y2) = (first.slope * min_x + first.intercept, first.slope * max_x + first.intercept);
        let _ = write!(
            svg,
            "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"black\" stroke-width=\"2\" stroke-dasharray=\"6 4\"/>",
            map_x(min_x),
            map_y(y1),
            map_x(max_x),
            map_y(y2)
        );
    }
    let _ = write!(
        svg,
        "<text x=\"{}\" y=\"390\" font-family=\"sans-serif\" font-size=\"12\" text-anchor=\"middle\">Expected (Catalog)</text>",
        x0 + 200.0
    );
    let _ = write!(
        svg,
        "<text x=\"{}\" y=\"388\" font-family=\"sans-serif\" font-size=\"12\" text-anchor=\"middle\" transform=\"rotate(-90 {} 200)\">Measured (Image)</text>",
        x0 + 12.0,
        x0 + 12.0
    );
    svg.push_str("</svg>");
    svg
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: DistributionParams = de(v)?;
    let path = e.resolve(&p.dist);
    let text = std::fs::read_to_string(&path)
        .map_err(|err| Error::param("pcc_distribution", format!("could not read {}: {err}", path.display())))?;
    let points = read_csv(&text)?;
    if points.is_empty() {
        return Err(Error::param("pcc_distribution", "the file holds no calibration point"));
    }
    let rg: Vec<CalibrationPoint> = points.iter().filter(|p| p.panel == "RG").cloned().collect();
    let bg: Vec<CalibrationPoint> = points.iter().filter(|p| p.panel == "BG").cloned().collect();
    if rg.is_empty() || bg.is_empty() {
        return Err(Error::param("pcc_distribution", "the file needs both the RG and the BG panel"));
    }
    let mut svg = String::new();
    svg.push_str(&panel(&rg, "R/G Distribution", 0.0, "#ff8080"));
    svg.push_str(&panel(&bg, "B/G Distribution", 400.0, "#8080ff"));
    let target = e.resolve(&p.out);
    std::fs::write(&target, svg).map_err(|err| Error::param("pcc_distribution", format!("could not write {}: {err}", target.display())))?;
    let fit = |set: &[CalibrationPoint]| set.first().map(|p| (p.slope, p.intercept)).unwrap_or((0.0, 0.0));
    let (sr, ir) = fit(&rg);
    let (sb, ib) = fit(&bg);
    Ok(Outcome::msg(format!(
        "PCC distribution: {} R/G points (slope {sr:.4}, intercept {ir:.4}), {} B/G points (slope {sb:.4}, intercept {ib:.4}) written to {}",
        rg.len(),
        bg.len(),
        target.display()
    )))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "pcc_distribution",
        aliases: &["pcc_dist"],
        usage: USAGE,
        summary: "Draw the R/G and B/G star distribution of a photometric calibration as an SVG",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new()
    }

    fn fixture(dir: &std::path::Path) -> std::path::PathBuf {
        let mut text = String::from("panel,cat,img,slope,intercept\n");
        for i in 0..8 {
            let cat = 0.8 + i as f64 * 0.05;
            text.push_str(&format!("RG,{cat:.4},{:.4},1.0000,0.0200\n", cat * 1.0 + 0.02));
            text.push_str(&format!("BG,{cat:.4},{:.4},0.9000,0.0500\n", cat * 0.9 + 0.05));
        }
        let path = dir.join("dist.csv");
        std::fs::write(&path, text).expect("the fixture");
        path
    }

    #[test]
    fn the_two_panels_are_drawn_with_every_point_and_the_fit() {
        let dir = std::env::temp_dir().join(format!("astrot-pccdist-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let csv = fixture(&dir);
        let out = dir.join("plot.svg");
        let mut e = engine();
        let outcome = e.exec_line(&format!("pcc_distribution -dist={} -out={}", csv.display(), out.display())).expect("the plot");
        assert!(outcome.messages[0].contains("8 R/G points"), "{:?}", outcome.messages);
        let svg = std::fs::read_to_string(&out).expect("the svg");
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"), "{svg}");
        assert!(svg.contains("R/G Distribution") && svg.contains("B/G Distribution"));
        assert_eq!(svg.matches("<circle").count(), 16);
        assert_eq!(svg.matches("stroke-dasharray").count(), 2);
    }

    #[test]
    fn a_file_without_one_panel_is_refused() {
        let dir = std::env::temp_dir().join(format!("astrot-pccdist-bad-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("one.csv");
        std::fs::write(&path, "panel,cat,img,slope,intercept\nRG,1.0,1.0,1.0,0.0\n").expect("the fixture");
        let mut e = engine();
        let err = e.exec_line(&format!("pcc_distribution -dist={}", path.display())).expect_err("one panel");
        assert!(err.to_string().contains("both the RG and the BG"), "{err}");
    }

    #[test]
    fn a_broken_row_is_reported_with_its_number() {
        let err = read_csv("panel,cat,img,slope,intercept\nRG,1.0,oops,1.0,0.0\n").expect_err("the row");
        assert!(err.to_string().contains("line 2"), "{err}");
    }
}
