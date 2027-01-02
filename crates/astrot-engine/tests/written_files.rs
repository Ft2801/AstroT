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

//! Files written and read back, selections of frames and empty borders, as a command line uses them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use astrot_core::{CardValue, Image, SampleFormat};
use astrot_engine::Engine;

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("astrot_written_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine(dir: &Path) -> Engine {
    let mut e = Engine::new();
    e.cwd = dir.to_path_buf();
    e.online = false;
    e
}

fn run(e: &mut Engine, lines: &[&str]) {
    for l in lines {
        e.exec_line(l).unwrap_or_else(|err| panic!("{l}: {err}"));
    }
}

/// A small image with a slope, different in each channel.
fn slope(w: usize, h: usize, channels: usize) -> Image {
    let at = |i: usize| 0.1 + 0.6 * (i % w) as f32 / w as f32 + 0.1 * (i / (w * h)) as f32;
    Image::from_planar(w, h, channels, (0..w * h * channels).map(at).collect()).unwrap()
}

fn put(path: PathBuf, img: &Image) {
    astrot_fits::write_image(path, img, SampleFormat::F32).unwrap();
}

fn level(path: PathBuf) -> f32 {
    astrot_io::load(path).unwrap().data()[0]
}

#[test]
fn the_format_of_a_file_is_the_one_of_its_name() {
    let dir = folder("names");
    let mut img = slope(20, 10, 3);
    img.meta.set("OBJECT", CardValue::Str("M 42".into()), "");
    put(dir.join("a.fit"), &img);
    let mut e = engine(&dir);
    run(&mut e, &["load a", "savexisf b.fit", "savexisf c", "linear_match a.fit c.xisf"]);
    assert!(!dir.join("b.fit").exists());
    for name in ["b.fit.xisf", "c.xisf"] {
        let bytes = std::fs::read(dir.join(name)).unwrap_or_default();
        assert!(bytes.starts_with(b"XISF0100"), "{name}: {:?}", astrot_core::disk::entries(&dir));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The compressed file says what the plain one says.
#[test]
fn a_compressed_file_keeps_the_history_and_its_checksum() {
    let dir = folder("packed");
    put(dir.join("a.fit"), &slope(40, 30, 1));
    let mut e = engine(&dir);
    run(&mut e, &["load a", "gauss 1", "setcompress 1 -type=rice 16", "save z -chksum"]);
    let (meta, ..) = astrot_fits::read_metadata(dir.join("z.fit.fz")).unwrap();
    let told = meta.cards.iter().any(|c| c.key == "HISTORY" && c.comment.contains("Gaussian"));
    assert!(told || !meta.history.is_empty(), "{:?}", meta.cards);
    let bytes = std::fs::read(dir.join("z.fit.fz")).unwrap();
    assert!(bytes.windows(8).any(|w| w == b"CHECKSUM") && bytes.windows(7).any(|w| w == b"DATASUM"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn names_made_from_the_header_hold_no_forbidden_sign() {
    let dir = folder("rename");
    let mut img = slope(12, 8, 1);
    img.meta.set("DATE-OBS", CardValue::Str("2027-01-02T21:30:05".into()), "");
    put(dir.join("a.fit"), &img);
    let mut e = engine(&dir);
    run(&mut e, &["header_batch -mask=a.fit \"-key=HIERARCH ESO DET TEMP\" -value=5"]);
    assert!(std::fs::read(dir.join("a.fit")).unwrap().windows(21).any(|w| w == b"HIERARCH ESO DET TEMP"));
    run(&mut e, &["header_batch -mask=a.fit \"-key=HIERARCH ESO DET TEMP\" -delete"]);
    assert!(!std::fs::read(dir.join("a.fit")).unwrap().windows(21).any(|w| w == b"HIERARCH ESO DET TEMP"));
    let _ = std::fs::remove_dir_all(dir);
}

/// A filter that cannot be read, or that does not exist, stops the stack: it would take every frame.
#[test]
fn a_wrong_filter_is_an_error() {
    let dir = folder("filters");
    for k in 0..3 {
        put(dir.join(format!("q{k}.fit")), &slope(20, 10, 1));
    }
    let mut e = engine(&dir);
    run(&mut e, &["link s"]);
    for word in ["-filter-fwhm=abc", "-filter-wfhm=80%", "-filter-round=150%", "-filter-quality=0%"] {
        assert!(e.exec_line(&format!("stack s mean none -out=z {word}")).is_err(), "{word}");
    }
    run(&mut e, &["stack s mean none -out=z"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// The same lines on a folder that has gained a frame, then lost two.
#[test]
fn a_second_run_takes_the_frames_of_now() {
    let dir = folder("again");
    let lights = dir.join("lights");
    std::fs::create_dir_all(&lights).unwrap();
    std::fs::create_dir_all(dir.join("process")).unwrap();
    for k in 0..4 {
        put(lights.join(format!("a{k}.fit")), &slope(160, 120, 1));
    }
    let count = || {
        let mut e = engine(&lights);
        run(&mut e, &["link \"L'Aquila 3.5nm\" -out=../process", "cd ../process", "seqsubsky \"L'Aquila 3.5nm_\" 1"]);
        run(&mut e, &["stack \"bkg_L'Aquila 3.5nm_\" sum -out=../r"]);
        astrot_io::load(dir.join("r.fit")).unwrap().meta.get_i64("STACKCNT")
    };
    assert_eq!(count(), Some(4));
    put(lights.join("a4.fit"), &slope(160, 120, 1));
    assert_eq!(count(), Some(5));
    std::fs::remove_file(lights.join("a3.fit")).unwrap();
    std::fs::remove_file(lights.join("a4.fit")).unwrap();
    assert_eq!(count(), Some(3));
    let _ = std::fs::remove_dir_all(dir);
}

/// With `-places` the frames have the numbers of the files, and the damaged one is never used.
#[test]
fn a_damaged_file_keeps_its_number() {
    let dir = folder("places");
    std::fs::create_dir_all(dir.join("p")).unwrap();
    for k in 1..=5 {
        let img = Image::from_planar(8, 8, 1, vec![k as f32 / 10.0; 64]).unwrap();
        astrot_io::save(dir.join(format!("a_{k}.xisf")), &img, &astrot_io::SaveOptions::default()).unwrap();
    }
    std::fs::write(dir.join("a_2.xisf"), b"XISF0100 damaged").unwrap();
    let mut e = engine(&dir);
    run(&mut e, &["convert s -places -out=p", "cd p", "unselect s 5 5", "setref s 3", "stack s mean none -filter-incl -out=z"]);
    assert!((level(dir.join("p/s_00003.fit")) - 0.3).abs() < 1e-5);
    let z = astrot_io::load(dir.join("p/z.fit")).unwrap();
    assert_eq!(z.meta.get_i64("STACKCNT"), Some(3));
    assert!((z.data()[0] - 0.8 / 3.0).abs() < 1e-4, "{}", z.data()[0]);
    assert!(engine(&dir).exec_line("convert s -places -ser").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sizes_and_options_out_of_reach_are_errors() {
    let dir = folder("sizes");
    put(dir.join("a.fit"), &slope(40, 30, 1));
    let mut e = engine(&dir);
    run(&mut e, &["load a"]);
    for line in ["binning -factor=200", "resample -width=1000000", "pm \"$a$*2\" zzz", "pm \"$a$*2\" -rescale 0.1"] {
        assert!(e.exec_line(line).is_err(), "{line}");
    }
    let size = |e: &Engine| e.image.as_ref().map(|i| (i.width(), i.height()));
    assert_eq!(size(&e), Some((40, 30)));
    run(&mut e, &["resizecanvas -left=-10"]);
    assert_eq!(size(&e), Some((30, 30)));
    run(&mut e, &["pm \"$a$\" -rescale 0.1 0.9 -nosum"]);
    let (lo, hi) = e.image.as_ref().unwrap().data().iter().fold((1.0f32, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!((lo - 0.1).abs() < 1e-5 && (hi - 0.9).abs() < 1e-5, "{lo} {hi}");
    let _ = std::fs::remove_dir_all(dir);
}

/// The empty border of a registered stack is no sky: the background keeps it empty and flattens the
/// rest as if it was not there.
#[test]
fn the_automatic_background_ignores_empty_borders() {
    let dir = folder("borders");
    let (w, h) = (360usize, 240usize);
    let noise = |i: usize| ((i as u32).wrapping_mul(2_654_435_761) >> 20) as f32 / 4096.0 * 0.002;
    let empty = |i: usize| i % w < 40 || i / w < 30;
    let data = (0..w * h).map(|i| if empty(i) { 0.0 } else { 0.1 + 0.05 * (i % w) as f32 / w as f32 + noise(i) }).collect();
    put(dir.join("a.fit"), &Image::from_planar(w, h, 1, data).unwrap());
    let mut e = engine(&dir);
    run(&mut e, &["load a", "subsky -auto"]);
    let once = e.image.take().unwrap();
    assert!((0..w * h).filter(|i| empty(*i)).all(|i| once.data()[i] == 0.0));
    let mean = |from: usize| {
        let of: Vec<f32> = (0..w * h).filter(|i| i / w >= 40 && (from..from + 30).contains(&(i % w))).map(|i| once.data()[i]).collect();
        of.iter().sum::<f32>() / of.len() as f32
    };
    let levels: Vec<f32> = [45, 120, 200, 320].map(mean).to_vec();
    assert!(levels.iter().all(|v| (v - levels[1]).abs() < 0.003), "{levels:?}");
    run(&mut e, &["load a", "subsky -auto"]);
    assert_eq!(e.image.unwrap().data(), once.data(), "the same result every time");
    let _ = std::fs::remove_dir_all(dir);
}

/// Where the longer exposure is empty the shorter one makes the composition, at its own scale.
#[test]
fn the_empty_border_of_an_exposure_is_not_averaged() {
    let dir = folder("hdr");
    let (w, h) = (96usize, 64usize);
    let scene = |i: usize| 0.02 + 0.6 * ((i % w + i / w) as f32 / (w + h) as f32);
    for (name, time, gap) in [("long", 100.0, 12), ("short", 25.0, 0)] {
        let data = (0..w * h).map(|i| if i % w < gap { 0.0 } else { scene(i) * time / 100.0 }).collect();
        let mut img = Image::from_planar(w, h, 1, data).unwrap();
        img.meta.set("EXPTIME", CardValue::Real(f64::from(time)), "");
        put(dir.join(format!("{name}.fit")), &img);
    }
    let mut e = engine(&dir);
    run(&mut e, &["hdr long.fit short.fit"]);
    let out = e.image.take().unwrap();
    let ratio = |i: usize| out.data()[i] / scene(i);
    let (border, inside) = (ratio(20 * w + 4), ratio(20 * w + 40));
    assert!((border / inside - 1.0).abs() < 0.05, "{border} {inside}");
    put(dir.join("four.fit"), &slope(20, 10, 4));
    assert!(e.exec_line("hdr four.fit four.fit").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

/// The header of every format goes into the JSON file, and a name with a forbidden sign is made
/// without it.
#[test]
fn the_header_is_told_for_every_format() {
    let dir = folder("json");
    let mut img = slope(20, 10, 1);
    img.meta.set("OBJECT", CardValue::Str("NGC 7000: east/west".into()), "");
    put(dir.join("a.fit"), &img);
    let mut e = engine(&dir);
    run(&mut e, &["load a", "savexisf x", "jsonmetadata a.fit -out=fit.json", "jsonmetadata x.xisf -out=xisf.json"]);
    for name in ["fit.json", "xisf.json"] {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        assert!(text.contains("NGC 7000: east/west"), "{name}: {text}");
    }
    run(&mut e, &["batch_rename \"-pattern={OBJECT}\" -apply"]);
    let names = astrot_core::disk::entries(&dir);
    assert!(!dir.join("a.fit").exists() && format!("{names:?}").contains("NGC"), "{names:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A layer moved down goes down on the screen, whichever way its rows are stored, and the sky
/// goes with it.
#[test]
fn a_moved_layer_goes_where_the_screen_says() {
    let dir = folder("layers");
    for top_down in [false, true] {
        let mut img = Image::from_planar(20, 12, 1, vec![0.1; 240]).unwrap();
        img.data_mut()[5 * 20 + 7] = 0.9;
        img.meta.display_top_down = top_down;
        put(dir.join("l.fit"), &img);
        let mut e = engine(&dir);
        run(&mut e, &["load l"]);
        let stored = e.image().unwrap().meta.display_top_down;
        run(&mut e, &["rgbcomp -layer=l -dx=2 -dy=3 -out=c", "load c"]);
        let out = e.image().unwrap();
        let at = out.data()[..240].iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        let row = if stored { 5 + 3 } else { 5 - 3 };
        assert_eq!((at % 20, at / 20), (9, row), "{top_down}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The palette has the header of its frames, not of the image that happens to be open.
#[test]
fn a_palette_has_the_header_of_its_frames() {
    let dir = folder("palette");
    for (name, object) in [("ha", "Rosette"), ("oiii", "Rosette"), ("other", "Moon")] {
        let mut img = slope(40, 30, 1);
        img.meta.set("OBJECT", CardValue::Str(object.into()), "");
        img.meta.set("FILTER", CardValue::Str(name.into()), "");
        put(dir.join(format!("{name}.fit")), &img);
    }
    let mut e = engine(&dir);
    run(&mut e, &["load other", "perfectpalette -ha=ha.fit -oiii=oiii.fit -palette=HOO -out=p.fit", "load p"]);
    let meta = &e.image().unwrap().meta;
    assert_eq!(meta.get_str("OBJECT"), Some("Rosette"));
    assert!(meta.get_str("FILTER").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

/// What cannot be done is refused and leaves the image as it was; a curve with two points one above
/// the other is a step.
#[test]
fn what_cannot_be_done_is_refused() {
    let dir = folder("refused");
    put(dir.join("m.fit"), &slope(20, 10, 1));
    put(dir.join("c.fit"), &slope(20, 10, 3));
    let mut e = engine(&dir);
    run(&mut e, &["load c"]);
    for line in ["rgbcomp m c m", "rgbcomp -layer=m -dx=500", "cd ~/a folder that is not there"] {
        let before = e.image().unwrap().clone();
        assert!(e.exec_line(line).is_err(), "{line}");
        assert_eq!(e.image().unwrap(), &before, "{line}");
    }
    run(&mut e, &["curves -points=0,0,0.5,0.2,0.5,0.8,1,1"]);
    assert!(e.image().unwrap().data().iter().all(|v| (0.0..=1.0).contains(v)));
    let _ = std::fs::remove_dir_all(dir);
}

/// A star leaves every channel of a colour image, and the neutralization without an area of the sky
/// says what it needs.
#[test]
fn an_erased_star_leaves_every_channel() {
    let dir = folder("erase");
    let (w, h) = (96, 80);
    let at = |i: usize| {
        let (x, y) = ((i % w) as f32 - 47.0, (i / w % h) as f32 - 40.0);
        0.05 + 0.002 * ((i * 7919) % 13) as f32 / 13.0 + 0.5 * (-(x * x + y * y) / 8.0).exp()
    };
    put(dir.join("s.fit"), &Image::from_planar(w, h, 3, (0..w * h * 3).map(at).collect()).unwrap());
    let mut e = engine(&dir);
    run(&mut e, &["load s", "ssr"]);
    for plane in e.image().unwrap().planes() {
        assert!(plane[40 * w + 47] < 0.06, "{}", plane[40 * w + 47]);
    }
    assert!(e.exec_line("background_neutralization").is_err());
    let _ = std::fs::remove_dir_all(dir);
}
