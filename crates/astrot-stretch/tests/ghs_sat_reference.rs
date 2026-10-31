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
use astrot_stretch::ghs_dialog::apply;
use astrot_stretch::ght::{ColourModel, GhtParams, StretchType};

/// One block of the evidence: the parameters and the colours with their output.
struct Block {
    /// B, D, LP, SP, HP and BP of the dialog.
    params: [f32; 6],
    stretch: StretchType,
    rows: Vec<([f32; 3], [f32; 3])>,
}

fn read_evidence() -> Vec<Block> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ghs_sat_reference.txt");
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
                "0" => StretchType::Linear,
                "1" => StretchType::PayneNormal,
                "2" => StretchType::PayneInverse,
                "3" => StretchType::Asinh,
                "4" => StretchType::InvAsinh,
                other => panic!("unknown stretch type {other}"),
            };
            let params = [1, 2, 3, 4, 5, 7].map(|i| fields[i].parse().unwrap());
            blocks.push(Block { params, stretch, rows: Vec::new() });
            continue;
        }
        assert_eq!(fields[0], "colour", "{line}");
        let number = |i: usize| fields[i].parse::<f32>().unwrap();
        let colour = [number(1), number(2), number(3)];
        let expected = [number(4), number(5), number(6)];
        blocks.last_mut().expect("a colour before its parameters").rows.push((colour, expected));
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
        bp: block.params[5],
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
fn the_saturation_mode_of_the_tstar_stretch_matches_the_reference() {
    let blocks = read_evidence();
    assert!(blocks.len() >= 8, "the evidence holds one block per parameter set");
    let mut worst = 0.0f32;
    for block in &blocks {
        let colours: Vec<[f32; 3]> = block.rows.iter().map(|row| row.0).collect();
        let mut img = image_of(&colours);
        apply(&mut img, &params_of(block)).expect("the saturation stretch runs");
        let pixels = img.pixel_count();
        for (index, row) in block.rows.iter().enumerate() {
            for channel in 0..3 {
                let got = img.data()[channel * pixels + index];
                let error = (got - row.1[channel]).abs();
                worst = worst.max(error);
                assert!(
                    error <= 3e-6,
                    "colour {:?} with {:?} {:?}: channel {channel} is {got}, the reference gives {}",
                    row.0,
                    block.params,
                    block.stretch,
                    row.1[channel]
                );
            }
        }
    }
    println!("worst |delta| of the saturation mode: {worst:e}");
}

#[test]
fn the_saturation_mode_leaves_the_hue_and_the_lightness_alone() {
    // The reference converts to HSL, stretches S and converts back, so the two other
    // components survive the roundtrip whatever the curve is.
    let pixel = [0.72f32, 0.31, 0.18];
    let lightness = (pixel[0].max(pixel[1]).max(pixel[2]) + pixel[0].min(pixel[1]).min(pixel[2])) / 2.0;
    let base = GhtParams {
        b: 0.5,
        d: 1.5,
        lp: 0.0,
        sp: 0.3,
        hp: 0.9,
        colour: ColourModel::Saturation,
        channels: ChannelMask([true, true, true]),
        ..GhtParams::default()
    };
    let mut img = image_of(&[pixel]);
    apply(&mut img, &base).unwrap();
    let out = [img.data()[0], img.data()[1], img.data()[2]];
    assert_ne!(out, pixel, "the saturation moves");
    let out_lightness = (out[0].max(out[1]).max(out[2]) + out[0].min(out[1]).min(out[2])) / 2.0;
    assert!((out_lightness - lightness).abs() < 2e-6, "{out_lightness} vs {lightness}");
    // the ordering of the channels, that is the hue, is unchanged
    let order = |c: [f32; 3]| {
        let mut idx = [0usize, 1, 2];
        idx.sort_by(|&a, &b| c[b].total_cmp(&c[a]));
        idx
    };
    assert_eq!(order(out), order(pixel), "{out:?} vs {pixel:?}");
}

#[test]
fn the_saturation_mode_of_a_mono_frame_falls_back_to_the_independent_stretch() {
    // `applyGHS` tests `m_channels < 3` before the colour model, so a mono buffer takes the
    // per-channel branch even when the dialog asks for saturation.
    let data = vec![0.0f32, 0.05, 0.2, 0.5, 0.85, 1.0];
    let mut mono = Image::from_planar(data.len(), 1, 1, data.clone()).unwrap();
    let mut expected = Image::from_planar(data.len(), 1, 1, data.clone()).unwrap();
    let saturation = GhtParams {
        b: 0.4,
        d: 1.2,
        lp: 0.0,
        sp: 0.3,
        hp: 0.9,
        colour: ColourModel::Saturation,
        channels: ChannelMask([true, true, true]),
        ..GhtParams::default()
    };
    apply(&mut mono, &saturation).unwrap();
    apply(&mut expected, &GhtParams { colour: ColourModel::Independent, ..saturation }).unwrap();
    assert_eq!(mono.data(), expected.data());
    // and it is not the identity: the curve really ran
    assert!(mono.data().iter().any(|&v| (v - data[0]).abs() > 0.0));
}

#[test]
fn the_saturation_mode_of_the_dialog_reaches_the_engine() {
    // The dialog value of `colorMode` is GHS_Saturation in the reference; the engine keeps the
    // three RGB channel toggles out of the way of the saturation branch.
    let mut img = image_of(&[[0.8f32, 0.2, 0.1]]);
    let params = GhtParams {
        b: 0.0,
        d: 1.0,
        lp: 0.0,
        sp: 0.25,
        hp: 0.9,
        colour: ColourModel::Saturation,
        channels: ChannelMask([false, true, false]),
        ..GhtParams::default()
    };
    let mut full = img.clone();
    apply(&mut img, &params).unwrap();
    apply(&mut full, &GhtParams { channels: ChannelMask([true, true, true]), ..params }).unwrap();
    assert_eq!(img.data(), full.data(), "the channel toggles are ignored by the saturation branch");
}
