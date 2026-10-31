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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

//! Demosaic a raw float32 mosaic file with one method and write the three float32 planes:
//! the command-line counterpart of the demosaicing tests.
//!
//! Usage: demosaic_raw <method> <width> <height> <c00> <c01> <c10> <c11> <in.f32> <out.f32> [scale]

use astrot_demosaic::{CfArray, ahd, amaze, bayerfast, dcb, hphd, igv, lmmse, markesteijn, rcd, vng4};

fn main() -> std::process::ExitCode {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).is_some_and(|m| m == "markesteijn") {
        if a.len() < 7 {
            eprintln!("usage: demosaic_raw markesteijn w h XTRANS36 in.f32 out.f32");
            return std::process::ExitCode::from(2);
        }
        let width = a[2].parse::<usize>().unwrap_or(0);
        let height = a[3].parse::<usize>().unwrap_or(0);
        let Some(cfa) = markesteijn::compile_xtrans_pattern(&a[4], false, 0, 0, 0) else {
            return std::process::ExitCode::from(3);
        };
        let Ok(bytes) = std::fs::read(&a[5]) else { return std::process::ExitCode::from(3) };
        let raw: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let Ok(out) = markesteijn::markesteijn_demosaic(width, height, &raw, &cfa) else { return std::process::ExitCode::from(5) };
        let mut bytes = Vec::with_capacity(width * height * 12);
        for plane in [&out.red, &out.green, &out.blue] {
            for value in plane {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        if std::fs::write(&a[6], bytes).is_err() {
            return std::process::ExitCode::from(6);
        }
        return std::process::ExitCode::SUCCESS;
    }
    if a.len() < 10 {
        eprintln!("usage: demosaic_raw method w h c00 c01 c10 c11 in out [scale]");
        return std::process::ExitCode::from(2);
    }
    let num = |i: usize| a[i].parse::<usize>().unwrap_or(0);
    let (w, h) = (num(2), num(3));
    let cfa: CfArray = [[num(4) as u32, num(5) as u32], [num(6) as u32, num(7) as u32]];
    let scale: f32 = a.get(10).and_then(|s| s.parse().ok()).unwrap_or(65535.0);
    let Ok(bytes) = std::fs::read(&a[8]) else { return std::process::ExitCode::from(3) };
    let raw: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let r = match a[1].as_str() {
        "rcd" => rcd::rcd_demosaic(w, h, &raw, &cfa),
        "bilinear" => bayerfast::bayerfast_demosaic(w, h, &raw, &cfa, 1.0),
        "vng" => vng4::vng4_demosaic(w, h, &raw, &cfa),
        "ahd" => ahd::ahd_demosaic(w, h, &raw, &cfa, &[[1.0; 4]; 3]),
        "amaze" => amaze::amaze_demosaic(w, h, &raw, &cfa, 1.0, 4, scale, scale),
        "dcb" => dcb::dcb_demosaic(w, h, &raw, &cfa, 1, true),
        "hphd" => hphd::hphd_demosaic(w, h, &raw, &cfa),
        "igv" => igv::igv_demosaic(w, h, &raw, &cfa),
        "lmmse" => lmmse::lmmse_demosaic(w, h, &raw, &cfa, 2),
        _ => return std::process::ExitCode::from(4),
    };
    let Ok(out) = r else { return std::process::ExitCode::from(5) };
    let mut bytes = Vec::with_capacity(w * h * 12);
    for plane in [&out.red, &out.green, &out.blue] {
        for v in plane.iter() {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    if std::fs::write(&a[9], bytes).is_err() {
        return std::process::ExitCode::from(6);
    }
    std::process::ExitCode::SUCCESS
}
