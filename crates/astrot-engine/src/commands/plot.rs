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

use std::fmt::Write as _;

use astrot_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PlotParams {
    dat: Option<String>,
    series: Option<String>,
    x: Option<String>,
    title: Option<String>,
    out: String,
    width: usize,
    height: usize,
}

const USAGE: &str = "plot [-dat=file.dat] [-series=name -x=name] [-title=text] [-width=800] [-height=480] [-out=plot.svg]";

fn parse(args: &[String]) -> Result<Value> {
    let mut p = PlotParams { dat: None, series: None, x: None, title: None, out: "plot.svg".into(), width: 800, height: 480 };
    for a in args {
        if !a.starts_with('-') {
            return Err(words::usage_err(USAGE));
        }
        let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
        match key {
            "dat" => p.dat = words::opt(args, "dat").map(str::to_string),
            "series" => p.series = words::opt(args, "series").map(str::to_string),
            "x" => p.x = words::opt(args, "x").map(str::to_string),
            "title" => p.title = words::opt(args, "title").map(str::to_string),
            "out" => p.out = words::opt(args, "out").unwrap_or("plot.svg").to_string(),
            "width" => p.width = words::int(words::opt(args, "width").unwrap_or("800"), "width")?.clamp(200, 8192) as usize,
            "height" => p.height = words::int(words::opt(args, "height").unwrap_or("480"), "height")?.clamp(150, 8192) as usize,
            _ => return Err(Error::param("plot", format!("Unknown parameter {a}, aborting."))),
        }
    }
    if p.dat.is_some() && (p.series.is_some() || p.x.is_some()) {
        return Err(Error::param("plot", "-dat reads a saved profile; -series and -x plot one array of the loaded image instead"));
    }
    if p.dat.is_none() && p.series.is_none() {
        return Err(words::usage_err(USAGE));
    }
    ser(&p)
}

/// One curve of the file: its label and its samples.
#[derive(Debug, Clone, PartialEq)]
struct Curve {
    label: String,
    y: Vec<f64>,
}

/// Read the `plot_save_dat` layout: `#x curve1 curve2`, then one line per sample.
fn read_dat(text: &str) -> Result<(Vec<f64>, Vec<Curve>)> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header = lines.next().ok_or_else(|| Error::param("plot", "the file is empty"))?;
    let names: Vec<&str> = header.split_whitespace().collect();
    if names.first() != Some(&"#x") || names.len() < 2 {
        return Err(Error::param("plot", "the first line must be #x followed by the series names"));
    }
    let mut curves: Vec<Curve> = names[1..].iter().map(|n| Curve { label: (*n).to_string(), y: Vec::new() }).collect();
    let mut xs = Vec::new();
    for (number, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() != names.len() {
            return Err(Error::param("plot", format!("line {} has {} values, the header names {}", number + 2, fields.len(), names.len())));
        }
        let mut values = Vec::with_capacity(fields.len());
        for f in &fields {
            let v: f64 = f.parse().map_err(|_| Error::param("plot", format!("line {}: {f} is not a number", number + 2)))?;
            if !v.is_finite() {
                return Err(Error::param("plot", format!("line {}: {f} is not finite", number + 2)));
            }
            values.push(v);
        }
        xs.push(values[0]);
        crate::parx::each_mut_zip(&mut (curves)[..], &(values[1..])[..], |c, v| {
            c.y.push(*v);
        });
    }
    if xs.is_empty() {
        return Err(Error::param("plot", "the file has no sample"));
    }
    Ok((xs, curves))
}

const COLOURS: &[&str] = &["#1f77b4", "#d62728", "#2ca02c", "#9467bd", "#ff7f0e", "#17becf"];

fn svg_of(xs: &[f64], curves: &[Curve], title: &str, xlabel: &str, width: usize, height: usize) -> String {
    let (w, h) = (width as f64, height as f64);
    let (left, right, top, bottom) = (70.0, 20.0, 40.0, 55.0);
    let (pw, ph) = (w - left - right, h - top - bottom);
    let min_x = xs.iter().copied().fold(f64::MAX, f64::min);
    let max_x = xs.iter().copied().fold(f64::MIN, f64::max);
    let min_y = curves.iter().flat_map(|c| c.y.iter().copied()).fold(f64::MAX, f64::min);
    let max_y = curves.iter().flat_map(|c| c.y.iter().copied()).fold(f64::MIN, f64::max);
    let (min_x, max_x) = if max_x > min_x { (min_x, max_x) } else { (min_x - 1.0, max_x + 1.0) };
    let (min_y, max_y) = if max_y > min_y { (min_y, max_y) } else { (min_y - 1.0, max_y + 1.0) };
    let mx = |v: f64| left + (v - min_x) / (max_x - min_x) * pw;
    let my = |v: f64| top + ph - (v - min_y) / (max_y - min_y) * ph;
    let mut svg = String::new();
    let _ =
        write!(svg, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">");
    let _ = write!(svg, "<rect width=\"{width}\" height=\"{height}\" fill=\"white\"/>");
    let _ = write!(
        svg,
        "<text x=\"{:.1}\" y=\"24\" font-family=\"sans-serif\" font-size=\"14\" text-anchor=\"middle\">{}</text>",
        w / 2.0,
        escape(title)
    );
    for i in 0..=4 {
        let fx = left + pw * i as f64 / 4.0;
        let fy = top + ph * i as f64 / 4.0;
        let _ = write!(svg, "<line x1=\"{fx:.2}\" y1=\"{top}\" x2=\"{fx:.2}\" y2=\"{:.2}\" stroke=\"#e4e4e4\"/>", top + ph);
        let _ = write!(svg, "<line x1=\"{left}\" y1=\"{fy:.2}\" x2=\"{:.2}\" y2=\"{fy:.2}\" stroke=\"#e4e4e4\"/>", left + pw);
        let xv = min_x + (max_x - min_x) * i as f64 / 4.0;
        let yv = max_y - (max_y - min_y) * i as f64 / 4.0;
        let _ = write!(
            svg,
            "<text x=\"{fx:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"10\" text-anchor=\"middle\">{xv:.4}</text>",
            top + ph + 16.0
        );
        let _ = write!(
            svg,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"10\" text-anchor=\"end\">{yv:.4}</text>",
            left - 6.0,
            fy + 3.0
        );
    }
    let _ = write!(svg, "<rect x=\"{left}\" y=\"{top}\" width=\"{pw:.2}\" height=\"{ph:.2}\" fill=\"none\" stroke=\"black\"/>");
    for (i, curve) in curves.iter().enumerate() {
        let colour = COLOURS[i % COLOURS.len()];
        let points: Vec<String> = curve.y.iter().zip(xs.iter()).map(|(y, x)| format!("{:.2},{:.2}", mx(*x), my(*y))).collect();
        let _ = write!(svg, "<polyline fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.5\" points=\"{}\"/>", points.join(" "));
        let ly = top + 14.0 + i as f64 * 16.0;
        let _ = write!(
            svg,
            "<line x1=\"{:.1}\" y1=\"{ly:.1}\" x2=\"{:.1}\" y2=\"{ly:.1}\" stroke=\"{colour}\" stroke-width=\"2\"/>",
            left + pw - 150.0,
            left + pw - 120.0
        );
        let _ = write!(
            svg,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"11\">{}</text>",
            left + pw - 116.0,
            ly + 4.0,
            escape(&curve.label)
        );
    }
    let _ = write!(
        svg,
        "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"12\" text-anchor=\"middle\">{}</text>",
        w / 2.0,
        h - 12.0,
        escape(xlabel)
    );
    svg.push_str("</svg>");
    svg
}

fn escape(text: &str) -> String {
    text.replace('&', "and").replace('<', "(").replace('>', ")").replace('"', "'")
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PlotParams = de(v)?;
    let (xs, curves, title, xlabel) = if let Some(path) = p.dat.as_deref() {
        let file = e.resolve(path);
        let text =
            std::fs::read_to_string(&file).map_err(|err| Error::param("plot", format!("could not read {}: {err}", file.display())))?;
        let (xs, curves) = read_dat(&text)?;
        let title =
            p.title.clone().unwrap_or_else(|| file.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Plot".into()));
        (xs, curves, title, "x".to_string())
    } else {
        let series = p.series.clone().unwrap_or_default().to_ascii_lowercase();
        let img = e.image.as_ref().ok_or(Error::NoImage)?;
        let plane = img.plane(0).ok_or_else(|| Error::param("plot", "the image has no channel"))?;
        let (w, h) = (img.width(), img.height());
        let (data, xlabel): (Vec<f64>, String) = match series.as_str() {
            "row" => {
                let y = h / 2;
                (crate::parx::collect_range(w, |x| f64::from(plane[y * w + x])), format!("x, row {y}"))
            }
            "col" | "column" => {
                let x = w / 2;
                (crate::parx::collect_range(h, |y| f64::from(plane[y * w + x])), format!("y, column {x}"))
            }
            "mean" => {
                let mut out = Vec::with_capacity(w);
                for x in 0..w {
                    let sum: f64 = (0..h).map(|y| f64::from(plane[y * w + x])).sum();
                    out.push(sum / h.max(1) as f64);
                }
                (out, "x, mean of the column".to_string())
            }
            other => return Err(Error::param("plot", format!("-series={other}, it is one of row, col, mean, or use -dat=file.dat"))),
        };
        let title = p.title.clone().unwrap_or_else(|| format!("{} of the image", series));
        let xs: Vec<f64> = crate::parx::collect_range(data.len(), |i| i as f64);
        (xs, vec![Curve { label: series, y: data }], title, xlabel)
    };
    let svg = svg_of(&xs, &curves, &title, &xlabel, p.width, p.height);
    let target = e.resolve(&p.out);
    std::fs::write(&target, svg).map_err(|err| Error::param("plot", format!("could not write {}: {err}", target.display())))?;
    Ok(Outcome::msg(format!("plot: {} series, {} samples written to {}", curves.len(), xs.len(), target.display())))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "plot",
        aliases: &["plot_profile"],
        usage: USAGE,
        summary: "Draw the curves of a profile file (Pipeline plot .dat) or a row of the image as an SVG",
        origins: &[Origin::Engine],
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
    use astrot_core::Image;

    fn engine() -> Engine {
        Engine::new()
    }

    #[test]
    fn a_profile_file_is_drawn_with_one_polyline_per_curve() {
        let dir = std::env::temp_dir().join(format!("astrot-plot-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let dat = dir.join("profile.dat");
        std::fs::write(&dat, "#x red green\n0 1 2\n1 3 4\n2 5 6\n").expect("the profile");
        let out = dir.join("p.svg");
        let mut e = engine();
        let outcome = e.exec_line(&format!("plot -dat={} -out={}", dat.display(), out.display())).expect("the plot");
        assert!(outcome.messages[0].contains("2 series, 3 samples"), "{:?}", outcome.messages);
        let svg = std::fs::read_to_string(&out).expect("the svg");
        assert_eq!(svg.matches("<polyline").count(), 2);
        assert!(svg.contains(">red<") && svg.contains(">green<"), "{svg}");
        assert!(svg.contains("0.0000") && svg.contains("6.0000"), "the axes carry the value range");
    }

    #[test]
    fn a_row_of_the_image_is_plotted_from_the_middle() {
        let mut e = engine();
        let w = 4;
        let h = 3;
        let data: Vec<f32> = (0..w * h).map(|i| i as f32).collect();
        let mut img = Image::from_planar(w, h, 1, data).expect("the image");
        img.meta.set("EXPTIME", astrot_core::CardValue::Real(1.0), "");
        e.image = Some(img);
        let dir = std::env::temp_dir().join(format!("astrot-plot-row-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("row.svg");
        let outcome = e.exec_line(&format!("plot -series=row -out={}", out.display())).expect("the row");
        assert!(outcome.messages[0].contains("4 samples"), "{:?}", outcome.messages);
        assert!(std::fs::read_to_string(&out).expect("the svg").contains("row 1"));
    }

    #[test]
    fn a_broken_profile_is_reported_with_its_line() {
        let err = read_dat("#x a b\n0 1\n").expect_err("the row is short");
        assert!(err.to_string().contains("line 2"), "{err}");
        let err = read_dat("x a\n0 1\n").expect_err("the header");
        assert!(err.to_string().contains("#x"), "{err}");
        let err = read_dat("#x a\n0 nan\n").expect_err("not finite");
        assert!(err.to_string().contains("not finite"), "{err}");
    }

    #[test]
    fn an_unknown_series_is_refused() {
        let mut e = engine();
        e.image = Some(Image::new(8, 8, 1).expect("the image"));
        let err = e.exec_line("plot -series=diagonal").expect_err("the series");
        assert!(err.to_string().contains("it is one of row, col, mean"), "{err}");
    }
}
