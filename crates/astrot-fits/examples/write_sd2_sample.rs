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

#![allow(clippy::expect_used, clippy::print_stdout)] // a one-shot sample writer

use astrot_core::Image;
use astrot_fits::CompressPlan;
use astrot_fits::tilecomp::write_zimage_image;

fn main() {
    let (w, h) = (96usize, 64usize);
    let mut data: Vec<f32> =
        (0..w * h).map(|i| 500.0 + 120.0 * (i as f32 * 0.05).sin() + ((i as u64 * 2654435761u64) % 991) as f32 * 0.07).collect();
    data[7 * w + 3] = 0.0;
    data[31 * w + 50] = 0.0;
    data[60 * w + 90] = 0.0;
    let mut img = Image::from_planar(w, h, 1, data).expect("image");
    img.meta.source_format = Some(astrot_core::SampleFormat::F32);
    write_zimage_image(std::path::Path::new("/tmp/ours_sd2.fit.fz"), &img, astrot_core::SampleFormat::F32, &CompressPlan::default())
        .expect("written");
    println!("written /tmp/ours_sd2.fit.fz");
}
