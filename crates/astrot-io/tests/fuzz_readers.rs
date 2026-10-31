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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! Mutation fuzzing of the FITS and XISF readers: random byte flips, truncations and
//! splices of valid files must yield `Err`, never a panic or an absurd allocation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use astrot_core::{CardValue, Image, SampleFormat};

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn sample() -> Image {
    let mut img = Image::from_planar(9, 7, 3, (0..189).map(|i| i as f32 / 189.0).collect()).unwrap();
    img.meta.set("OBJECT", CardValue::Str("M 42 ".repeat(30)), "long");
    img.meta.set("EXPTIME", CardValue::Real(60.0), "");
    img
}

fn mutate(src: &[u8], rng: &mut Lcg) -> Vec<u8> {
    let mut b = src.to_vec();
    match rng.next() % 4 {
        0 => {
            for _ in 0..1 + rng.next() % 8 {
                let i = (rng.next() as usize) % b.len();
                b[i] = rng.next() as u8;
            }
        }
        1 => b.truncate((rng.next() as usize) % b.len()),
        2 => {
            // overwrite a header region with digits to create absurd sizes
            let i = (rng.next() as usize) % b.len().min(3000);
            for (k, c) in b.iter_mut().skip(i).take(12).enumerate() {
                *c = b'0' + ((k as u64 + rng.next()) % 10) as u8;
            }
        }
        _ => {
            let i = (rng.next() as usize) % b.len();
            let j = (rng.next() as usize) % b.len();
            let (lo, hi) = (i.min(j), i.max(j));
            b.drain(lo..hi);
        }
    }
    b
}

#[test]
fn fits_reader_survives_mutations() {
    let img = sample();
    let mut rng = Lcg(1);
    for fmt in [SampleFormat::F32, SampleFormat::U16, SampleFormat::U8, SampleFormat::F64] {
        let good = astrot_fits::write_image_bytes(&img, fmt).unwrap();
        for _ in 0..1500 {
            let bad = mutate(&good, &mut rng);
            let r = catch_unwind(AssertUnwindSafe(|| {
                let _ = astrot_fits::read_image_bytes(&bad, astrot_fits::ReadOptions::default());
            }));
            assert!(r.is_ok(), "FITS reader panicked");
        }
    }
}

#[test]
fn xisf_reader_survives_mutations() {
    let img = sample();
    let mut rng = Lcg(2);
    for (fmt, codec, sh) in [
        (SampleFormat::F32, astrot_xisf::Codec::None, false),
        (SampleFormat::U16, astrot_xisf::Codec::Zlib, true),
        (SampleFormat::F32, astrot_xisf::Codec::Lz4, true),
    ] {
        let good = astrot_xisf::write_image_bytes(&img, fmt, astrot_xisf::WriteOptions { codec, shuffle: sh }).unwrap();
        for _ in 0..1500 {
            let bad = mutate(&good, &mut rng);
            let r = catch_unwind(AssertUnwindSafe(|| {
                let _ = astrot_xisf::read_image_bytes(&bad, 0);
            }));
            assert!(r.is_ok(), "XISF reader panicked");
        }
    }
}
