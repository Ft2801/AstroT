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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! Every row of a window reaches its command: the ones that hold text, the ones beside a line of
//! words and the ones another row used to hide.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use astrot_core::Image;
use astrot_engine::Engine;
use serde_json::{Value, json};

fn picture(channels: usize) -> Image {
    let (w, h) = (48usize, 36usize);
    let data = (0..w * h * channels).map(|i| ((i * 37 + i / w * 11) % 251) as f32 / 300.0 + 0.02 * (i / (w * h)) as f32).collect();
    Image::from_planar(w, h, channels, data).unwrap()
}

/// The command run from the values its window opens on, with some rows changed.
fn from_window(channels: usize, command: &str, rows: &[(&str, Value)]) -> Result<Engine, String> {
    let mut e = Engine::new();
    e.image = Some(picture(channels));
    let mut v = e.dialog_defaults(command).expect("the window has values");
    for (k, x) in rows {
        v[*k] = x.clone();
    }
    e.exec_json(command, &v).map_err(|e| e.to_string())?;
    Ok(e)
}

fn data(e: &Engine) -> Vec<f32> {
    e.image.as_ref().unwrap().data().to_vec()
}

#[test]
fn the_free_angle_of_the_rotation_is_used() {
    let ten = from_window(1, "rotate", &[("turn", json!("")), ("degrees", json!(10.0))]).unwrap();
    let forty = from_window(1, "rotate", &[("turn", json!("")), ("degrees", json!(40.0))]).unwrap();
    let mut line = Engine::new();
    line.image = Some(picture(1));
    line.exec_line("rotate 10").unwrap();
    assert_eq!(data(&ten), data(&line), "the window does what the command line does");
    assert_ne!(data(&ten), data(&forty));
}

#[test]
fn a_side_of_the_upscale_decides_over_the_factor() {
    let size = |rows: &[(&str, Value)]| {
        let e = from_window(1, "resample", rows).unwrap();
        let i = e.image.as_ref().unwrap();
        (i.width(), i.height())
    };
    assert_eq!(size(&[("width", json!(96)), ("height", json!(0))]), (96, 72));
    assert_eq!(size(&[("width", json!(0)), ("height", json!(18))]), (24, 18));
    assert_eq!(size(&[("width", json!(60)), ("height", json!(60))]), (60, 60));
    assert_eq!(size(&[("factor", json!(2.0)), ("width", json!(0)), ("height", json!(0))]), (96, 72));
}

#[test]
fn a_row_beside_the_words_of_a_command_is_used() {
    let base = from_window(1, "rgradient", &[("xc", json!(20.0)), ("yc", json!(15.0))]).unwrap();
    for (key, value) in [("dr", json!(7.0)), ("dalpha", json!(25.0)), ("xc", json!(5.0))] {
        let changed = from_window(1, "rgradient", &[("xc", json!(20.0)), ("yc", json!(15.0)), (key, value)]).unwrap();
        assert_ne!(data(&base), data(&changed), "{key}");
    }
}

#[test]
fn the_numbers_of_a_mask_written_as_text_are_used() {
    let mask = |rows: &[(&str, Value)]| from_window(3, "mask_from_lum", rows).map(|e| e.mask.unwrap().to_vec());
    let human = mask(&[]).unwrap();
    let red = mask(&[("human", json!(false)), ("rw", json!("1")), ("gw", json!("0")), ("bw", json!("0"))]).unwrap();
    assert_ne!(human, red);
    assert!(mask(&[("bitdepth", json!("12"))]).is_err(), "a depth that does not exist is refused");
    assert!(mask(&[("human", json!(false)), ("rw", json!("much"))]).is_err(), "a word is not a weight");
}

#[test]
fn the_field_rotation_follows_the_coordinates() {
    let run = |rows: &[(&str, Value)]| {
        let mut e = Engine::new();
        let mut v = e.dialog_defaults("field_rotation").unwrap();
        for (k, x) in rows {
            v[*k] = x.clone();
        }
        e.exec_json("field_rotation", &v).unwrap().data.unwrap()
    };
    let at = |ra: f64| run(&[("mode", json!("radec")), ("ra", json!(ra)), ("dec", json!(20.0)), ("date", json!("2026-01-10T22:00:00"))]);
    assert_ne!(at(80.0), at(140.0));
    assert_eq!(run(&[("ra", json!(80.0))]), run(&[("ra", json!(140.0))]), "with azimuth and altitude the coordinates wait");
}

#[test]
fn a_jpeg_xl_keeps_sixteen_bits_unless_eight_are_asked() {
    let dir = std::env::temp_dir().join(format!("astrot-rows-jxl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut e = Engine::new();
    e.cwd = dir.clone();
    let source = picture(3);
    e.image = Some(source.clone());
    e.exec_line("savejxl deep -quality=100").unwrap();
    e.exec_line("savejxl small -quality=100 -8bit").unwrap();
    let error = |name: &str| {
        let back = astrot_io::load(dir.join(name)).unwrap();
        let mut worst = 0f32;
        for c in 0..3 {
            for y in 0..36 {
                for x in 0..48 {
                    let at = |i: &Image, y: usize| i.data()[(c * 36 + y) * 48 + x];
                    let straight = (at(&back, y) - at(&source, y)).abs();
                    let turned = (at(&back, 35 - y) - at(&source, y)).abs();
                    worst = worst.max(if source.meta.display_top_down == back.meta.display_top_down { straight } else { turned });
                }
            }
        }
        worst
    };
    let (deep, small) = (error("deep.jxl"), error("small.jxl"));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(deep < 1.0 / 60000.0, "16 bits: {deep}");
    assert!(small > 1.0 / 2000.0 && small < 1.0 / 250.0, "8 bits: {small}");
}
