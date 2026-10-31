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
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

use astrot_core::Image;
use astrot_stretch::ChannelMask;
use astrot_stretch::ght::{ColourModel, GhtParams, StretchType, apply, apply_u16};

/// One block of the evidence: the parameters and the colours with their two outputs.
struct Block {
    params: [f32; 5],
    stretch: StretchType,
    rows: Vec<([f32; 3], [f32; 3], [u16; 3])>,
}

fn read_evidence() -> Vec<Block> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ght_sat_reference.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    let mut blocks: Vec<Block> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields[0] == "params" {
            let stretch = match fields[6] {
                "0" => StretchType::PayneNormal,
                "1" => StretchType::PayneInverse,
                "2" => StretchType::Asinh,
                "3" => StretchType::InvAsinh,
                other => panic!("unknown stretch type {other}"),
            };
            let params = [1, 2, 3, 4, 5].map(|i| fields[i].parse().unwrap());
            blocks.push(Block { params, stretch, rows: Vec::new() });
            continue;
        }
        assert_eq!(fields[0], "colour", "{line}");
        let number = |i: usize| fields[i].parse::<f32>().unwrap();
        let colour = [number(1), number(2), number(3)];
        let float = [number(4), number(5), number(6)];
        let word = [7, 8, 9].map(|i| fields[i].parse::<u16>().unwrap());
        blocks.last_mut().expect("a colour before its parameters").rows.push((colour, float, word));
    }
    blocks
}

fn params_of(block: &Block) -> GhtParams {
    GhtParams {
        b: block.params[0],
        d: block.params[1],
        lp: block.params[2],
        sp: block.params[3],
        hp: block.params[4],
        bp: 0.0,
        stretch: block.stretch,
        colour: ColourModel::Saturation,
        channels: ChannelMask([true, true, true]),
        ..GhtParams::default()
    }
}

fn image_of(colours: &[[f32; 3]]) -> Image {
    let mut img = Image::new(colours.len(), 1, 3).unwrap();
    let pixels = img.pixel_count();
    for (index, colour) in colours.iter().enumerate() {
        for (channel, &value) in colour.iter().enumerate() {
            img.data_mut()[channel * pixels + index] = value;
        }
    }
    img
}

#[test]
fn the_floating_path_of_the_saturation_model_matches_the_reference() {
    let blocks = read_evidence();
    assert!(blocks.len() >= 6, "the evidence holds one block per parameter set");
    let mut worst = 0.0f32;
    for block in &blocks {
        let colours: Vec<[f32; 3]> = block.rows.iter().map(|row| row.0).collect();
        let mut img = image_of(&colours);
        apply(&mut img, &params_of(block)).expect("the saturation stretch runs");
        let pixels = img.pixel_count();
        for (index, row) in block.rows.iter().enumerate() {
            let expected = row.1;
            for (channel, &want) in expected.iter().enumerate() {
                let got = img.data()[channel * pixels + index];
                let error = (got - want).abs();
                worst = worst.max(error);
                assert!(
                    error <= 2e-6,
                    "colour {:?} with {:?} {:?}: channel {channel} is {got}, the reference gives {}",
                    row.0,
                    block.params,
                    block.stretch,
                    expected[channel]
                );
            }
        }
    }
    println!("worst |delta| of the floating path: {worst:e}");
}

#[test]
fn the_sixteen_bit_path_of_the_saturation_model_matches_the_reference() {
    let blocks = read_evidence();
    for block in &blocks {
        let colours: Vec<[f32; 3]> = block.rows.iter().map(|row| row.0).collect();
        let mut img = image_of(&colours);
        apply_u16(&mut img, &params_of(block)).expect("the saturation stretch runs");
        let pixels = img.pixel_count();
        for (index, row) in block.rows.iter().enumerate() {
            for channel in 0..3 {
                let got = (f64::from(img.data()[channel * pixels + index]) * 65535.0).round() as i32;
                let expected = i32::from(row.2[channel]);
                assert_eq!(
                    got, expected,
                    "colour {:?} with {:?} {:?}: channel {channel} is {got}, the reference gives {expected}",
                    row.0, block.params, block.stretch
                );
            }
        }
    }
}

#[test]
fn a_grey_pixel_keeps_its_value_and_its_saturation_of_zero() {
    // `apply_sat_ght_to_fits` special-cases a saturation of zero before the curve, so a grey
    // frame comes out of the stretch unchanged whatever the parameters are.
    let colors = [[0.0f32, 0.0, 0.0], [0.2, 0.2, 0.2], [0.5, 0.5, 0.5], [1.0, 1.0, 1.0]];
    let mut img = image_of(&colors);
    let params = GhtParams {
        b: 0.8,
        d: 2.0,
        lp: 0.0,
        sp: 0.3,
        hp: 0.9,
        colour: ColourModel::Saturation,
        channels: ChannelMask([true, true, true]),
        ..GhtParams::default()
    };
    apply(&mut img, &params).unwrap();
    let pixels = img.pixel_count();
    for (index, colour) in colors.iter().enumerate() {
        for channel in 0..3 {
            assert_eq!(img.data()[channel * pixels + index], colour[channel], "grey {colour:?} at channel {channel}");
        }
    }
}

#[test]
fn the_saturation_model_needs_a_colour_frame_and_every_channel() {
    let mut mono = Image::new(4, 4, 1).unwrap();
    let params = GhtParams {
        d: 1.0,
        sp: 0.3,
        hp: 1.0,
        colour: ColourModel::Saturation,
        channels: ChannelMask([true, true, true]),
        ..GhtParams::default()
    };
    let err = apply(&mut mono, &params).unwrap_err().to_string();
    assert!(err.contains("cannot apply saturation stretch to a mono image"), "the message of the reference: {err}");

    let mut rgb = Image::new(4, 4, 3).unwrap();
    let partial = GhtParams { channels: ChannelMask([true, false, true]), ..params };
    let err = apply(&mut rgb, &partial).unwrap_err().to_string();
    assert!(err.contains("all channels must be selected"), "{err}");
}
