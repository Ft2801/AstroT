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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use astrot_core::SampleFormat;
use astrot_ui::AstroTApp;

fn synthetic(app: &mut AstroTApp) -> u64 {
    let (w, h, c) = (16, 12, 3);
    let data: Vec<f32> = (0..w * h * c).map(|i| (0.05 + 0.4 * ((i * 37) % 97) as f32 / 96.0).min(1.0)).collect();
    let img = astrot_core::Image::from_planar(w, h, c, data).unwrap();
    app.session.add_image("synthetic.fit", img, None)
}

#[test]
fn save_depth_choices_match_tstar_per_format() {
    use astrot_core::SampleFormat as S;
    // FITS/TIFF/XISF: The reference's four entries, in the reference's order.
    for ext in ["fit", "fits", "fts", "tif", "tiff"] {
        let o = AstroTApp::save_depth_options(ext);
        assert_eq!(
            o.iter().map(|e| e.0).collect::<Vec<_>>(),
            ["32-bit Float", "32-bit Integer", "16-bit Integer", "8-bit Integer"],
            "{ext}"
        );
        assert_eq!(o.iter().map(|e| e.1).collect::<Vec<_>>(), [S::F32, S::U32, S::U16, S::U8], "{ext}");
    }
    // XISF adds the AstroT Float16 entry after the reference's four.
    let o = AstroTApp::save_depth_options("xisf");
    assert_eq!(o.last().unwrap().1, S::F16);
    // PNG: 16/8; JPG: 8 only.
    assert_eq!(AstroTApp::save_depth_options("png").iter().map(|e| e.1).collect::<Vec<_>>(), [S::U16, S::U8]);
    assert_eq!(AstroTApp::save_depth_options("jpg").len(), 1);
    assert_eq!(AstroTApp::save_depth_options("jpeg").len(), 1);
}

#[test]
fn saved_files_carry_the_dialog_depth() {
    let dir = std::env::temp_dir().join("astrot-ui-save-formats");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = AstroTApp::default();
    let doc = synthetic(&mut app);
    for (ext, sample, expect_bits) in
        [("fit", SampleFormat::F32, -32i64), ("fit", SampleFormat::U32, 32), ("fit", SampleFormat::U16, 16), ("fit", SampleFormat::U8, 8)]
    {
        let p = dir.join(format!("d-{sample:?}.{ext}"));
        app.session.save_with_options(doc, &p, Some(sample), false).unwrap();
        // the FITS writer picks BITPIX from the sample format: F32 -> -32, U32 -> 32...
        let bytes = std::fs::read(&p).unwrap();
        let head = &bytes[..bytes.len().min(2880)];
        let card = head.chunks(80).find(|c| c.starts_with(b"BITPIX")).expect("no FITS BITPIX card");
        let card = String::from_utf8_lossy(card).into_owned();
        let val: i64 = card[10..].split('/').next().unwrap_or("").trim().parse().unwrap_or(0);
        assert_eq!(val, expect_bits, "card: {card}");
        assert_eq!(head.len() % 2880, 0);
        std::fs::remove_file(&p).ok();
    }
}

#[test]
fn xisf_float16_round_trip_keeps_values_and_format() {
    let dir = std::env::temp_dir().join("astrot-ui-xisf-f16");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = AstroTApp::default();
    let doc = synthetic(&mut app);
    let p = dir.join("half.xisf");
    app.session.save_with_options(doc, &p, Some(SampleFormat::F16), false).unwrap();
    let got = astrot_io::load(&p).unwrap();
    assert_eq!(got.meta.source_format, Some(SampleFormat::F16));
    let want = app.session.doc(doc).unwrap().image.clone();
    let maxd = want.data().iter().zip(got.data()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(maxd <= 0.5 * 2f32.powi(-10) + 1e-7, "half-precision deviation {maxd}");
    std::fs::remove_file(&p).ok();
}

#[test]
fn jpeg_saves_and_loads_back_as_rgb() {
    let dir = std::env::temp_dir().join("astrot-ui-jpeg");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = AstroTApp::default();
    let doc = synthetic(&mut app);
    let p = dir.join("shot.jpg");
    // default = quality 100 (the reference Save dialog)
    app.session.save(doc, &p).unwrap();
    let bytes = std::fs::read(&p).unwrap();
    assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF]);
    let got = astrot_io::load(&p).unwrap();
    assert_eq!(got.channels(), 3, "AstroT loadStandard normalises to 3 channels");
    std::fs::remove_file(&p).ok();
}

#[test]
fn open_mode_accepts_the_tstar_filter_extensions() {
    use astrot_ui::state::BrowserMode as B;
    // The reference Open filter: fits fit tiff tif png jpg jpeg xisf + the raw list.
    for (ext, want) in [
        ("fit", true),
        ("fits", true),
        ("fts", true),
        ("xisf", true),
        ("tif", true),
        ("tiff", true),
        ("png", true),
        ("jpg", true),
        ("jpeg", true),
        ("cr2", true),
        ("cr3", true),
        ("raf", true),
        ("dng", true),
        ("ari", true),
        ("obm", false),
        ("r3d", false),
        ("atsf", false),
        ("ssf", false),
        ("js", false),
    ] {
        assert_eq!(astrot_ui::save_file_accept(B::Open, ext), want, "open {ext}");
        assert_eq!(astrot_ui::save_file_accept(B::Save, ext), want && !astrot_io::raw::is_raw_ext(ext), "save {ext}");
    }
    // RAW extensions must NOT be offered in Save As (the reference has no raw writer).
    assert!(!astrot_ui::save_file_accept(B::Save, "nef"));
    assert!(astrot_ui::save_file_accept(B::Script, "atsf"));
    assert!(astrot_ui::save_file_accept(B::Script, "ssf"));
    assert!(astrot_ui::save_file_accept(B::JsEdit, "js"));

    // The browser window must render such a listing without panicking.
    let mut app = AstroTApp::default();
    let _doc = synthetic(&mut app);
    let tmp = std::env::temp_dir().join("astrot-ui-open-ext");
    std::fs::create_dir_all(&tmp).unwrap();
    for n in ["a.jpg", "b.jpeg", "c.CR2", "d.png"] {
        std::fs::write(tmp.join(n), b"x").unwrap();
    }
    app.state.add_window(
        "Open Image",
        astrot_ui::state::WindowKind::Browser { mode: B::Open, dir: tmp.display().to_string(), name: String::new() },
        [520.0, 460.0],
    );
    let mut host = astrot_ui::Headless::new(1200.0, 800.0, 1.0);
    host.frame(&mut app);
    for n in ["a.jpg", "b.jpeg", "c.CR2", "d.png"] {
        std::fs::remove_file(tmp.join(n)).ok();
    }
}
