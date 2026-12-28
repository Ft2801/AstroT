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
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use astrot_core::{CardValue, Image};
use astrot_engine::Engine;

/// A 60x40 frame whose data start at column 7 and stop before row 35 (rows as stored), with a
/// plate solution.
fn bordered() -> Image {
    let (w, h) = (60, 40);
    let mut v = vec![0.0f32; w * h];
    for y in 0..35 {
        for x in 7..w {
            v[y * w + x] = 0.2 + ((x * 13 + y * 7) % 50) as f32 * 0.01;
        }
    }
    let mut img = Image::from_planar(w, h, 1, v).expect("a frame");
    for (k, val) in [("CTYPE1", "RA---TAN"), ("CTYPE2", "DEC--TAN")] {
        img.meta.set(k, CardValue::Str(val.into()), "");
    }
    for (k, val) in [
        ("CRVAL1", 83.8),
        ("CRVAL2", -5.4),
        ("CRPIX1", 30.5),
        ("CRPIX2", 20.5),
        ("CD1_1", -0.0003),
        ("CD1_2", 0.0),
        ("CD2_1", 0.0),
        ("CD2_2", 0.0003),
    ] {
        img.meta.set(k, CardValue::Real(val), "");
    }
    img
}

#[test]
fn the_empty_borders_are_cut_and_the_solution_follows() {
    let mut e = Engine::new();
    e.cwd = std::env::temp_dir();
    e.image = Some(bordered());
    let out = e.exec_line("autocrop").expect("autocrop runs");
    let img = e.image.as_ref().expect("an image");
    assert_eq!((img.width(), img.height()), (53, 35), "{:?}", out.messages);
    assert!(img.data().iter().all(|v| *v > 0.0));
    let crpix1 = img.meta.get_f64("CRPIX1").expect("CRPIX1");
    assert!((crpix1 - 23.5).abs() < 1e-9, "CRPIX1 {crpix1}");
    // a second run has nothing left to remove
    let again = e.exec_line("autocrop -margin=0").expect("autocrop runs");
    assert!(again.messages.iter().any(|m| m.contains("no empty border")), "{:?}", again.messages);
    e.exec_line("autocrop -margin=3").expect("autocrop runs");
    let img = e.image.as_ref().expect("an image");
    assert_eq!((img.width(), img.height()), (53, 35), "a frame with no empty border keeps its margin");
    assert!(e.exec_line("autocrop -size=3").is_err());
}

#[test]
fn a_cropped_file_keeps_its_sample_format() {
    let dir = std::env::temp_dir().join(format!("astrot-autocrop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("result.fit");
    let mut e = Engine::new();
    e.cwd = dir.clone();
    e.image = Some(bordered());
    e.exec_line("set16bits").expect("16 bits");
    e.exec_line("save result").expect("saved");
    let mut e = Engine::new();
    e.cwd = dir.clone();
    e.exec_line(&format!("load \"{}\"", path.display())).expect("loaded");
    e.exec_line("autocrop -margin=2").expect("autocrop runs");
    e.exec_line(&format!("save \"{}\"", path.display())).expect("saved");
    let back = astrot_io::load(&path).expect("read back");
    assert_eq!((back.width(), back.height()), (49, 31));
    assert_eq!(back.meta.source_format, Some(astrot_core::SampleFormat::U16));
    let _ = std::fs::remove_dir_all(&dir);
}
