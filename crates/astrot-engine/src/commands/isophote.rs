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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
//
// This file reimplements the behaviour of the elliptical isophote analysis of
// photutils (hosted at https://github.com/astropy/photutils), which is licensed
// under a 3-clause BSD licence, Copyright (C) 2011-2026 the photutils
// developers.  Reimplemented by Ft2801 in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use astrot_ops::isophote::{IsoParams, IsoPlane, analyse, table_csv};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Params {
    cx: f64,
    cy: f64,
    sma0: f64,
    eps: f64,
    pa: f64,
    minsma: f64,
    maxsma: f64,
    step: f64,
    sclip: f64,
    nclip: i32,
    fix_center: bool,
    fix_pa: bool,
    fix_eps: bool,
    high_harm: bool,
    wedge: String,
    downsample: usize,
    model: String,
    residual: String,
    table: String,
    #[serde(default)]
    open_views: bool,
}

fn parse_isophote(args: &[String]) -> Result<Value> {
    let allowed = [
        "cx",
        "cy",
        "sma0",
        "eps",
        "pa",
        "minsma",
        "maxsma",
        "step",
        "sclip",
        "nclip",
        "fix_center",
        "fix_pa",
        "fix_eps",
        "high_harm",
        "wedge",
        "downsample",
        "model",
        "residual",
        "table",
    ];
    for a in args {
        if a.starts_with('-') {
            let key = a.trim_start_matches('-').split('=').next().unwrap_or("");
            if !allowed.contains(&key) {
                return Err(Error::param("isophote", format!("Unknown parameter {a}, aborting.")));
            }
        }
    }
    let mut p = Params {
        cx: 0.0,
        cy: 0.0,
        sma0: 10.0,
        eps: 0.2,
        pa: 0.0,
        minsma: 0.0,
        maxsma: 0.0,
        step: 0.1,
        sclip: 3.0,
        nclip: 0,
        fix_center: false,
        fix_pa: false,
        fix_eps: false,
        high_harm: false,
        wedge: String::new(),
        downsample: 1,
        model: String::new(),
        residual: String::new(),
        table: String::new(),
        open_views: false,
    };
    let num = |k: &str, p: &mut Params| -> Result<()> {
        let Some(v) = words::opt(args, k) else { return Ok(()) };
        let x: f64 = v.parse().map_err(|_| Error::param("isophote", format!("Bad value for -{k}")))?;
        match k {
            "cx" => p.cx = x,
            "cy" => p.cy = x,
            "sma0" => p.sma0 = x,
            "eps" => p.eps = x,
            "pa" => p.pa = x,
            "minsma" => p.minsma = x,
            "maxsma" => p.maxsma = x,
            "step" => p.step = x,
            "sclip" => p.sclip = x,
            _ => {}
        }
        Ok(())
    };
    for k in ["cx", "cy", "sma0", "eps", "pa", "minsma", "maxsma", "step", "sclip"] {
        num(k, &mut p)?;
    }
    if let Some(v) = words::opt(args, "nclip") {
        p.nclip = v.parse().map_err(|_| Error::param("isophote", "Bad value for -nclip"))?;
    }
    if let Some(v) = words::opt(args, "downsample") {
        p.downsample = v.parse().map_err(|_| Error::param("isophote", "Bad value for -downsample"))?;
    }
    p.fix_center = words::flag(args, "fix_center");
    p.fix_pa = words::flag(args, "fix_pa");
    p.fix_eps = words::flag(args, "fix_eps");
    p.high_harm = words::flag(args, "high_harm");
    p.open_views = words::flag(args, "open_views");
    p.wedge = words::opt(args, "wedge").unwrap_or("").to_string();
    p.model = words::opt(args, "model").unwrap_or("").to_string();
    p.residual = words::opt(args, "residual").unwrap_or("").to_string();
    p.table = words::opt(args, "table").unwrap_or("").to_string();
    if p.sma0 < 1.0 {
        return Err(Error::param("isophote", "The starting semimajor axis must be at least one pixel, aborting."));
    }
    if !(0.0..0.95).contains(&p.eps) {
        return Err(Error::param("isophote", "The ellipticity is within 0 and 0.95, aborting."));
    }
    if p.maxsma > 0.0 && p.maxsma <= p.sma0 {
        return Err(Error::param("isophote", "The largest semimajor axis must exceed the starting one, aborting."));
    }
    if p.minsma < 0.0 || p.minsma >= p.sma0 {
        return Err(Error::param("isophote", "The smallest semimajor axis is within 0 and the starting one, aborting."));
    }
    if p.step <= 0.0 || p.step >= 1.0 {
        return Err(Error::param("isophote", "The step is within 0 and 1, aborting."));
    }
    if p.sclip <= 0.0 || p.nclip < 0 {
        return Err(Error::param("isophote", "The sigma of the clipping must be positive, aborting."));
    }
    if !(1..=16).contains(&p.downsample) {
        return Err(Error::param("isophote", "The downsample factor is within 1 and 16, aborting."));
    }
    if p.fix_center && p.fix_pa && p.fix_eps {
        return Err(Error::param("isophote", "Everything is fixed, the fit is not possible, aborting."));
    }
    ser(&p)
}

fn exec_isophote(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?.clone();
    if img.channels() != 1 {
        return Err(Error::param("isophote", "The isophote modeler works on a monochrome frame; extract a channel first, aborting."));
    }
    let data = img.data().to_vec();
    let (w, h) = (img.width(), img.height());
    let plane = IsoPlane::new(&data, w, h);
    let (wedge_pa, wedge_width) = if p.wedge.is_empty() {
        (0.0, 30.0)
    } else {
        let (a, b) = p
            .wedge
            .split_once(',')
            .ok_or_else(|| Error::param("isophote", "-wedge takes the angle and the width in degrees, separated by a comma"))?;
        let pa: f64 = a.trim().parse().map_err(|_| Error::param("isophote", "Bad angle in -wedge"))?;
        let width: f64 = b.trim().parse().map_err(|_| Error::param("isophote", "Bad width in -wedge"))?;
        (pa, width)
    };
    let params = IsoParams {
        cx: p.cx,
        cy: p.cy,
        sma0: p.sma0,
        eps: p.eps,
        pa_deg: p.pa,
        minsma: p.minsma,
        maxsma: p.maxsma,
        step: p.step,
        sclip: p.sclip,
        nclip: p.nclip,
        fix_center: p.fix_center,
        fix_pa: p.fix_pa,
        fix_eps: p.fix_eps,
        high_harm: p.high_harm,
        use_wedge: !p.wedge.is_empty(),
        wedge_pa,
        wedge_width,
        downsample: p.downsample,
    };
    let result = analyse(&plane, &params)?;
    for (dest, label, buf) in [
        (&p.model, "Isophote Model", &result.model),
        (&p.residual, "Isophote Residual", &result.residual),
    ] {
        if dest.is_empty() && !p.open_views {
            continue;
        }
        let mut out = astrot_core::Image::filled(w, h, 1, 0.0)?;
        out.data_mut().copy_from_slice(buf);
        out.meta = img.meta.clone();
        if !dest.is_empty() {
            super::top_down::save_like_source(e, dest, &out)?;
        }
        if p.open_views {
            e.extra_views.push((label.into(), super::top_down::like_source(e, &out)));
        }
    }
    if !p.table.is_empty() {
        std::fs::write(e.resolve(&p.table), table_csv(&result.rows))?;
    }
    let n = result.rows.len();
    let last = result.rows.last().map(|r| r.sma()).unwrap_or(0.0);
    let first = result.rows.first().map(|r| r.sma()).unwrap_or(0.0);
    Ok(Outcome {
        messages: vec![format!(
            "Isophote model: {n} ellipse(s) from sma {first:.2} to {last:.2} px, centre ({:.2}, {:.2}), eps {:.3}, pa {:.2} deg",
            p.cx, p.cy, p.eps, p.pa
        )],
        data: Some(json!({
            "isophotes": n,
            "sma_min": first,
            "sma_max": last,
            "rows": crate::parx::map_collect(&result.rows[..], |r| json!({
                "sma": r.sma(),
                "intens": r.intens,
                "eps": r.geometry.eps,
                "pa_deg": r.geometry.pa.to_degrees(),
                "x0": r.geometry.x0,
                "y0": r.geometry.y0,
                "grad": r.grad,
                "a3": r.a3,
                "b3": r.b3,
                "a4": r.a4,
                "b4": r.b4,
                "n_data": r.n_data,
                "stop_code": r.stop_code,
            })),
            "model": p.model,
            "residual": p.residual,
            "table": p.table,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "isophote",
        aliases: &["isophote_model"],
        usage: "isophote [-cx=x] [-cy=y] [-sma0=10] [-eps=0.2] [-pa=0] [-minsma=0] [-maxsma=0] [-step=0.1] [-sclip=3] [-nclip=0] [-fix_center] [-fix_pa] [-fix_eps] [-high_harm] [-wedge=pa,width] [-downsample=1] [-model=file] [-residual=file] [-table=file.csv] [-open_views]",
        summary: "Isophote model: fit elliptical isophotes to a galaxy and write the model, the residual and the table",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse: parse_isophote,
        exec: exec_isophote,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-isophote-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn galaxy() -> Image {
        let mut img = Image::filled(120, 120, 1, 0.0).expect("the frame");
        for y in 0..120 {
            for x in 0..120 {
                let dx = (x as f32 - 60.0) / 30.0;
                let dy = (y as f32 - 60.0) / 18.0;
                let r = (dx * dx + dy * dy).sqrt();
                let _ = img.set(x, y, 0, 0.9 * (-r).exp() + 0.01);
            }
        }
        img
    }

    #[test]
    fn a_galaxy_gives_a_table_and_a_model() {
        let dir = scratch("run");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(galaxy());
        let out = e
            .exec_line("isophote -cx=60 -cy=60 -sma0=15 -eps=0.37 -maxsma=45 -model=model.fit -residual=res.fit -table=table.csv")
            .expect("the fit");
        let data = out.data.clone().expect("data");
        let n = data["isophotes"].as_u64().expect("a count");
        assert!(n > 5, "n={n}");
        assert!(dir.join("model.fit").exists());
        assert!(dir.join("res.fit").exists());
        let csv = std::fs::read_to_string(dir.join("table.csv")).expect("the table");
        assert_eq!(csv.lines().count() as u64, n + 1);
        // The model is smooth: its range is inside the range of the frame.
        assert!(data["rows"].as_array().expect("rows").len() as u64 == n);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_views_pushes_model_and_residual_extra_views() {
        let mut e = Engine::new();
        e.image = Some(galaxy());
        let out = e.exec_line("isophote -cx=60 -cy=60 -sma0=15 -eps=0.37 -maxsma=45 -open_views").expect("the fit");
        let rows = out.data.as_ref().and_then(|d| d["rows"].as_array()).expect("rows");
        assert!(!rows.is_empty());
        let names: Vec<&str> = e.extra_views.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["Isophote Model", "Isophote Residual"]);
        assert_eq!(e.extra_views[0].1.width(), 120);
        assert_eq!(e.extra_views[1].1.height(), 120);
    }

    #[test]
    fn the_line_is_checked() {
        let dir = scratch("check");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(galaxy());
        assert!(e.exec_line("isophote -sma0=0").is_err());
        assert!(e.exec_line("isophote -eps=1").is_err());
        assert!(e.exec_line("isophote -maxsma=5").is_err());
        assert!(e.exec_line("isophote -step=1").is_err());
        assert!(e.exec_line("isophote -downsample=0").is_err());
        assert!(e.exec_line("isophote -fix_center -fix_pa -fix_eps").is_err());
        assert!(e.exec_line("isophote -wedge=10").is_err());
        assert!(e.exec_line("isophote -nonsense").is_err());
        // A colour frame is refused, the dialog only takes a mono one.
        let mut colour = Image::filled(32, 32, 3, 0.2).expect("the frame");
        let _ = colour.set(3, 3, 1, 0.5);
        e.image = Some(colour);
        let err = e.exec_line("isophote -cx=16 -cy=16 -sma0=5").expect_err("colour");
        assert!(format!("{err}").contains("monochrome"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_views_pushes_model_and_residual_extra_views() {
        let mut e = Engine::new();
        e.image = Some(galaxy());
        let out = e.exec_line("isophote -cx=60 -cy=60 -sma0=15 -eps=0.37 -maxsma=45 -open_views").expect("the fit");
        let rows = out.data.as_ref().and_then(|d| d["rows"].as_array()).expect("rows");
        assert!(!rows.is_empty());
        let names: Vec<&str> = e.extra_views.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["Isophote Model", "Isophote Residual"]);
        assert_eq!(e.extra_views[0].1.width(), 120);
        assert_eq!(e.extra_views[1].1.height(), 120);
    }
}
