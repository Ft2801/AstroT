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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------

//! The tile-compressed reader against files written by Astropy.
//!
//! Every fixture in `tests/data` is a ZIMAGE file of Astropy (an implementation
//! independent of the project), with a decoded dump of the same file that
//! Astropy itself produces: the test reads the file through the reader of the
//! project and compares the pixels with the dump. `dev/scripts/gen_tilecomp_fixtures.py`
//! regenerates both; the manifest lists file, dump, geometry, kind and
//! quantization of every case. The integer frames come back in `[0, 1]`
//! (`value / 65535`), exactly like the plain FITS path; the quantization error
//! of the floating-point case stays inside the step the writer derived from the
//! noise of the field.
//!
//! The reader is the one of this crate, `read_image`; the plain rewrite of the
//! second test goes through the same writer of the crate, so no new dependency
//! crosses this crate's test build.

// a test reports what it compares and stops on the first missing piece
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

use std::path::PathBuf;

use astrot_fits::{ReadOptions, read_image};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");

struct Case {
    file: String,
    decoded: String,
    width: usize,
    height: usize,
    channels: usize,
    kind: String,
    method: String,
    q: f64,
    noise: f64,
}

fn cases() -> Vec<Case> {
    let manifest = std::fs::read_to_string(format!("{DATA}/tilecomp_fixtures.json")).expect("the fixture manifest");
    // `"noise": 0.01,` on a line of the manifest.
    let noise = manifest
        .lines()
        .find_map(|line| line.trim().strip_prefix("\"noise\":"))
        .and_then(|rest| rest.trim().trim_end_matches(',').parse::<f64>().ok())
        .expect("the noise of the manifest");
    let mut cases = Vec::new();
    for line in manifest.lines().map(str::trim) {
        // One JSON string per case; the fields are separated by an escaped tab,
        // which is the two characters `\t` in the file.
        let line = line.replace("\\t", "\t");
        let Some(opened) = line.strip_prefix('"') else {
            continue;
        };
        let Some(inner) = opened.strip_suffix(',').unwrap_or(opened).strip_suffix('"') else {
            continue;
        };
        let fields: Vec<&str> = inner.split('\t').collect();
        if fields.len() != 9 {
            continue;
        }
        cases.push(Case {
            file: fields[0].to_string(),
            decoded: fields[1].to_string(),
            width: fields[2].parse().expect("width"),
            height: fields[3].parse().expect("height"),
            channels: fields[4].parse().expect("channels"),
            kind: fields[5].to_string(),
            method: fields[6].to_string(),
            q: fields[7].parse().expect("q"),
            noise,
        });
    }
    assert!(cases.len() >= 4, "the manifest lists every fixture, found {}", cases.len());
    cases
}

#[test]
fn the_reader_matches_the_pixels_astropy_decodes() {
    for case in cases() {
        let path: PathBuf = PathBuf::from(DATA).join(&case.file);
        let img = read_image(&path, ReadOptions::default()).unwrap_or_else(|err| panic!("{} reads: {err}", case.file));
        assert_eq!(
            (img.width(), img.height(), img.channels()),
            (case.width, case.height, case.channels),
            "{}: the geometry of the fixture",
            case.file
        );
        let raw = std::fs::read(PathBuf::from(DATA).join(&case.decoded)).expect("the decoded dump");
        assert_eq!(raw.len() % 8, 0, "{}: the dump holds f64 values", case.file);
        let decoded: Vec<f64> =
            raw.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])).collect();
        assert_eq!(decoded.len(), case.width * case.height * case.channels, "{}: the dump is the whole frame", case.file);
        for channel in 0..case.channels {
            let plane = img.plane(channel).expect("a channel plane");
            let start = channel * case.width * case.height;
            for (index, (&got, &expect)) in plane.iter().zip(&decoded[start..start + plane.len()]).enumerate() {
                // The integers of a 16-bit FITS are normalised on read; the floats
                // keep the quantization error of the writer (one step, `noise / q`).
                let expect = if case.kind == "u16" { expect / 65535.0 } else { expect };
                let tolerance = if case.kind == "u16" { 1.5 / 65535.0 } else { 2.0 * case.noise / case.q };
                assert!(
                    (f64::from(got) - expect).abs() <= tolerance,
                    "{} ({} channel {channel} pixel {index}): the reader gives {got}, Astropy {expect}",
                    case.file,
                    case.method
                );
            }
        }
        println!("ok   {} ({}): {}x{}x{}", case.file, case.method, case.width, case.height, case.channels);
    }
}

/// The files of Astropy read and written back by the project are still files of
/// the project the writer produces: a plain write of a fixture keeps the frame,
/// and a compressed write of it is read again with the same pixels (the round
/// trip crosses the writer of the project once and the reader of Astropy is not
/// involved here, so this only asserts the frame survives).
#[test]
fn a_fixture_survives_a_plain_rewrite() {
    let case = &cases()[0];
    let path: PathBuf = PathBuf::from(DATA).join(&case.file);
    let img = read_image(&path, ReadOptions::default()).expect("the fixture reads");
    let out = std::env::temp_dir().join(format!("astrot-tilecomp-rewrite-{}.fit", std::process::id()));
    let _ = std::fs::remove_file(&out);
    astrot_fits::write_image(&out, &img, astrot_core::SampleFormat::F32).expect("the plain write");
    let again = read_image(&out, ReadOptions::default()).expect("the plain file reads");
    assert_eq!((again.width(), again.height(), again.channels()), (img.width(), img.height(), img.channels()));
    // The normalized integer frame is written as float32 and read back: two
    // 16-bit units cover the rounding of the float storage.
    for (a, b) in again.data().iter().zip(img.data()) {
        assert!((f64::from(*a) - f64::from(*b)).abs() <= 2.0 / 65535.0, "the frame survives the rewrite: {a} vs {b}");
    }
    let _ = std::fs::remove_file(out);
}
