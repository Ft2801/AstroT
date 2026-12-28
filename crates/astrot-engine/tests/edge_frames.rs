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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! Frames at the edge of what a tool can be given (black, constant, a few pixels wide) come out
//! finite, and the rows of every window start inside their own limits.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use astrot_core::Image;
use astrot_engine::{Engine, ParamKind};
use serde_json::json;

fn run(command: &str, params: serde_json::Value, frame: Image) -> Vec<f32> {
    let mut e = Engine::new();
    e.cwd = std::env::temp_dir();
    e.image = Some(frame);
    let mut p = e.dialog_defaults(command).unwrap_or_else(|| json!({}));
    for (k, v) in params.as_object().expect("an object") {
        p[k.as_str()] = v.clone();
    }
    e.exec_json(command, &p).unwrap_or_else(|err| panic!("{command}: {err}"));
    e.image.expect("an image").data().to_vec()
}

fn flat(w: usize, h: usize, c: usize, v: f32) -> Image {
    Image::from_planar(w, h, c, vec![v; w * h * c]).expect("a frame")
}

#[test]
fn black_and_constant_frames_stay_finite() {
    let finite = |v: &[f32]| v.iter().all(|x| x.is_finite());
    assert!(run("log", json!({}), flat(40, 32, 3, 0.0)).iter().all(|v| *v == 0.0));
    assert!(finite(&run("log", json!({}), flat(40, 32, 1, 0.5))));
    assert!(run("grey_flat", json!({}), flat(40, 32, 1, 0.0)).iter().all(|v| *v == 0.0));
    assert!(run("classical_denoise", json!({ "method": "wavelet" }), flat(40, 32, 3, 0.0)).iter().all(|v| *v == 0.0));
    assert!(run("solar_process", json!({ "normalize": true }), flat(40, 32, 3, 0.0)).iter().all(|v| v.is_finite()));
    assert!(run("deconv", json!({ "method": "vancittert" }), flat(40, 32, 1, 0.0)).iter().all(|v| *v == 0.0));
}

#[test]
fn a_symmetry_point_past_the_highlight_limit_gives_a_finite_curve() {
    let data: Vec<f32> = (0..1280).map(|i| 0.6 + (i % 40) as f32 * 0.01).collect();
    let out = run("autoghs", json!({ "shadows_clipping": 3.0 }), Image::from_planar(40, 32, 1, data).expect("a frame"));
    assert!(out.iter().all(|v| v.is_finite()) && out[39] > out[0]);
}

#[test]
fn the_jxl_settings_are_checked_whoever_sends_them() {
    for wrong in [json!({ "quality": 1000.0 }), json!({ "effort": 0 })] {
        let mut e = Engine::new();
        e.image = Some(flat(4, 4, 1, 0.5));
        let mut p = json!({ "path": "never_written", "quality": 94.0, "effort": 7, "force_8bit": false });
        for (k, v) in wrong.as_object().expect("an object") {
            p[k.as_str()] = v.clone();
        }
        let err = e.exec_json("savejxl", &p).expect_err("out of range").to_string();
        assert!(err.contains("must be"), "{err}");
    }
}

#[test]
fn every_default_is_inside_its_limits() {
    let e = Engine::new();
    let mut wrong = Vec::new();
    for c in e.commands() {
        for p in c.params {
            let ok = match p.kind {
                ParamKind::Float { min, max, default, .. } => min < max && (min..=max).contains(&default),
                ParamKind::Int { min, max, default } => min < max && (min..=max).contains(&default),
                ParamKind::IntChoice { options, default } => options.iter().any(|(v, _)| *v == default),
                ParamKind::Choice { options, default } => options.iter().any(|(v, _)| *v == default),
                _ => true,
            };
            if !ok {
                wrong.push(format!("{}.{}", c.name, p.key));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
