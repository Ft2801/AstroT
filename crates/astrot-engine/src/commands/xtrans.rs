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

use astrot_calib::xtrans::{self, PixelBuffer, XtransPreferences};
use astrot_core::Image;
use astrot_core::{Result, RowOrder};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

fn pref_box(e: &Engine, name: &str) -> [i64; 4] {
    std::array::from_fn(|i| {
        let key = format!("gui_prepro.{name}_{}", ["x", "y", "w", "h"][i]);
        e.prefs.get(&key).and_then(|value| value.trim().parse().ok()).unwrap_or(0)
    })
}

fn preferences(e: &Engine) -> XtransPreferences {
    XtransPreferences { autofocus: pref_box(e, "xtrans_af"), sample: pref_box(e, "xtrans_sample") }
}

fn parse_fix_xtrans(args: &[String]) -> Result<Value> {
    if !args.is_empty() {
        return Err(crate::words::usage_err("fix_xtrans"));
    }
    ser(&())
}

fn exec_fix_xtrans(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let (): () = de(v)?;
    let mut messages = Vec::new();
    let (width, height, instrument, pattern, bottom_up, mut samples) = {
        let img = e.image()?;
        let instrument = img.meta.get_str("INSTRUME").unwrap_or_default().to_string();
        let pattern = img.meta.get_str("BAYERPAT").unwrap_or_default().trim_end().to_string();
        let use_header = e.prefs.get("debayer.use_bayer_header").map(|value| value.trim().eq_ignore_ascii_case("true")).unwrap_or(true);
        let bottom_up = use_header && img.meta.row_order == RowOrder::BottomUp;
        (img.width(), img.height(), instrument, pattern, bottom_up, cfa::plan_plane(img, 0))
    };
    let boxes = xtrans::resolve_boxes(&instrument, width, height, preferences(e))?;
    if boxes.unknown_camera {
        messages.push(format!("Fix X-Trans: Unknown camera {instrument}, trying to read information from preferences."));
    }
    let report = match &mut samples {
        Samples::Floats(values) => xtrans::correct_pixels(PixelBuffer::Floats(values), width, height, &pattern, boxes, bottom_up)?,
        Samples::Words(values) => xtrans::correct_pixels(PixelBuffer::Words(values), width, height, &pattern, boxes, bottom_up)?,
    };
    cfa::set_plan_plane(e.image_mut()?, 0, &samples);
    messages.push(format!(
        "Fix X-Trans: {} pixels of AF type {} corrected by {:.6} (mean of the others {:.6}, mean of the AF pixels {:.6})",
        report.corrected_pixels, report.auto_focus_type, report.correction, report.mean_other, report.mean_auto_focus,
    ));
    Ok(Outcome {
        messages,
        data: Some(json!({
            "type": report.auto_focus_type,
            "fudge": report.correction,
            "corrected": report.corrected_pixels,
            "af_box": report.boxes.autofocus,
            "sample_box": report.boxes.sample,
            "means": report.class_corrections,
        })),
    })
}

/// The `fix_xtrans` kernel on a frame of a conversion: the image in, the corrected image out.
/// The boxes come from the same preferences the command reads.
pub(super) fn fix_xtrans_image(e: &Engine, mut img: Image, messages: &mut Vec<String>) -> Result<Image> {
    let instrument = img.meta.get_str("INSTRUME").unwrap_or_default().to_string();
    let pattern = img.meta.get_str("BAYERPAT").unwrap_or_default().trim_end().to_string();
    let (width, height) = (img.width(), img.height());
    let use_header = e.prefs.get("debayer.use_bayer_header").map(|value| value.trim().eq_ignore_ascii_case("true")).unwrap_or(true);
    let bottom_up = use_header && img.meta.row_order == RowOrder::BottomUp;
    let boxes = xtrans::resolve_boxes(&instrument, width, height, preferences(e))?;
    if boxes.unknown_camera {
        messages.push(format!("Fix X-Trans: Unknown camera {instrument}, trying to read information from preferences."));
    }
    let mut samples = cfa::plan_plane(&img, 0);
    let report = match &mut samples {
        Samples::Floats(values) => xtrans::correct_pixels(PixelBuffer::Floats(values), width, height, &pattern, boxes, bottom_up)?,
        Samples::Words(values) => xtrans::correct_pixels(PixelBuffer::Words(values), width, height, &pattern, boxes, bottom_up)?,
    };
    cfa::set_plan_plane(&mut img, 0, &samples);
    messages.push(format!(
        "Fix X-Trans: {} pixels of AF type {} corrected by {:.6} (mean of the others {:.6}, mean of the AF pixels {:.6})",
        report.corrected_pixels, report.auto_focus_type, report.correction, report.mean_other, report.mean_auto_focus,
    ));
    Ok(img)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "fix_xtrans",
        aliases: &[],
        usage: "fix_xtrans",
        summary: "Pipeline fix_xtrans: correct the auto-focus pixels of an X-Trans sensor",
        origins: &[Origin::Engine],
        needs_image: true,
        records_history: true,
        parse: parse_fix_xtrans,
        exec: exec_fix_xtrans,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use astrot_core::{CardValue, Image, Metadata};
    use serde_json::Value;

    const CFA_PATTERN: &str = "GGRGGRGGRGGRRRGRRGGGRGGRGGRGGRRRGRRG";

    fn engine_with_xtrans_image() -> Engine {
        let mut img = Image::new(36, 36, 1).expect("image allocation succeeds");
        img.meta.set("BAYERPAT", CardValue::Str(CFA_PATTERN.to_string()), "CFA pattern");
        let mut engine = Engine::new();
        for (prefix, width, height) in [("xtrans_af", 35, 35), ("xtrans_sample", 35, 35)] {
            for (suffix, value) in [("x", 0), ("y", 0), ("w", width), ("h", height)] {
                engine.prefs.insert(format!("gui_prepro.{prefix}_{suffix}"), value.to_string());
            }
        }
        engine.image = Some(img);
        engine
    }

    #[test]
    fn the_registered_command_uses_the_shared_xtrans_kernel() {
        let mut engine = engine_with_xtrans_image();
        let outcome = engine.exec_line("fix_xtrans").expect("the command runs");
        assert!(outcome.data.as_ref().and_then(|value| value.get("corrected")).and_then(Value::as_u64).is_some());
        assert!(outcome.messages.iter().any(|line| line.starts_with("Fix X-Trans:")));
    }

    #[test]
    fn missing_metadata_and_arguments_are_reported() {
        let mut engine = Engine::new();
        engine.image = Some(Image::new(4, 4, 1).expect("image allocation succeeds"));
        let err = engine.exec_line("fix_xtrans").expect_err("no preference boxes exist");
        assert!(err.to_string().contains("No information available in preferences."));
        assert!(engine.exec_line("fix_xtrans -x").is_err());
    }

    #[test]
    fn the_default_metadata_row_order_is_unspecified() {
        assert_eq!(Metadata::default().row_order, RowOrder::Unspecified);
    }

    /// The class of an auto-focus pixel of the fixture, `None` for an ordinary photosite:
    /// `parse_af_matrix` rotates the twelve-row matrix until its greens agree with the pattern,
    /// and the class is read at the rotated position.
    fn auto_focus_class(pattern: &str, x: usize, y: usize) -> Option<u8> {
        const MATRIX: &[u8; 72] = b"G0-G0-G3-G3---G--GG1-G1-G0-G0---G--GG2-G2-G1-G1---G--GG3-G3-G2-G2---G--G";
        let offset = (0..36).step_by(6).find(|offset| (0..36).all(|j| (pattern.as_bytes()[j] == b'G') == (MATRIX[j + offset] != b'-')))?;
        let byte = MATRIX[((y % 12) * 6 + (x % 6) + offset) % 72];
        if byte.is_ascii_digit() { Some(byte - b'0') } else { None }
    }

    #[test]
    fn a_real_xtrans_raw_frame_is_decoded_and_corrected() {
        let bytes = include_bytes!("../../../astrot-io/tests/data/synthetic_xtrans.dng");
        let mut img = astrot_io::raw::decode_raw_bytes(bytes).expect("the DNG decodes");
        let pattern = img.meta.bayer_pattern().unwrap_or_default().to_string();
        assert_eq!(pattern.len(), 36, "{pattern}");
        let (width, height) = (img.width(), img.height());
        // Mean of the class-`kind` auto-focus pixels, or of the ordinary greens when `kind` is
        // `None`.
        let mean_of = |image: &Image, kind: Option<u8>| -> f64 {
            let mut sum = 0.0;
            let mut count = 0usize;
            for y in 0..height {
                for x in 0..width {
                    let class = auto_focus_class(&pattern, x, y);
                    let ordinary_green = class.is_none() && pattern.as_bytes()[(y % 6) * 6 + (x % 6)] == b'G';
                    if class == kind || (kind.is_none() && ordinary_green) {
                        sum += f64::from(image.get(x, y, 0).unwrap_or(0.0));
                        count += 1;
                    }
                }
            }
            if count == 0 { f64::NAN } else { sum / count as f64 }
        };
        let bright_before = mean_of(&img, Some(2));
        let green_before = mean_of(&img, None);
        assert!(bright_before > green_before, "the fixture carries the brighter class: {bright_before} against {green_before}");
        let mut engine = Engine::new();
        for prefix in ["xtrans_af", "xtrans_sample"] {
            for (suffix, value) in [("x", 0), ("y", 0), ("w", width as i64 - 1), ("h", height as i64 - 1)] {
                engine.prefs.insert(format!("gui_prepro.{prefix}_{suffix}"), value.to_string());
            }
        }
        let image = std::mem::replace(&mut img, Image::new(1, 1, 1).expect("placeholder"));
        engine.image = Some(image);
        let outcome = engine.exec_line("fix_xtrans").expect("the correction runs");
        assert!(outcome.messages.iter().any(|line| line.starts_with("Fix X-Trans:")), "{:?}", outcome.messages);
        let corrected = engine.image().expect("the corrected frame");
        let bright_after = mean_of(corrected, Some(2));
        let green_after = mean_of(corrected, None);
        assert!((bright_after - green_after).abs() < 0.02, "the auto-focus class follows the greens: {bright_after} against {green_after}");
        assert!((green_after - green_before).abs() < 1e-6, "the ordinary greens are untouched: {green_after} against {green_before}");
    }

    /// A frame of a real X-Trans camera, decoded by the RAW reader of TStar and
    /// corrected end to end. The download is 25 MB, so it is not in the repository: point
    /// `ASTROT_REAL_RAF` at a Fujifilm RAF (the X-E1 frame of `raw.pixls.us` is the one this case
    /// was written against) and run `cargo test -p astrot-engine --lib commands::xtrans -- --ignored`.
    #[test]
    #[ignore = "needs ASTROT_REAL_RAF, the path of a Fujifilm RAF"]
    fn a_fuji_raf_of_a_real_camera_carries_its_xtrans_grid_and_is_corrected() {
        let file = std::env::var("ASTROT_REAL_RAF").expect("ASTROT_REAL_RAF holds the path of a RAF");
        let path = std::path::Path::new(&file);
        let img = astrot_io::raw::decode_raw(path).expect("the RAF decodes");
        let pattern = img.meta.bayer_pattern().unwrap_or_default().trim_end().to_string();
        let (width, height) = (img.width(), img.height());
        assert_eq!(img.channels(), 1, "a colour filter array has one plane");
        assert_eq!(pattern.len(), 36, "{pattern}");
        // A 6x6 X-Trans tile holds eight red, twenty green and eight blue sites.
        let census = ['R', 'G', 'B'].map(|c| pattern.bytes().filter(|b| *b == c as u8).count());
        assert_eq!(census, [8, 20, 8], "{pattern}");
        assert!(width > 1000 && height > 1000, "a full sensor frame: {width}x{height}");
        // The green mask of the auto-focus matrix has to agree with the pattern of the sensor, or
        // the correction refuses the frame: a third of the sites carry a class, the rest are the
        // ordinary greens and the red or blue sites.
        let classes = (0..width).filter(|x| auto_focus_class(&pattern, *x, 0).is_some()).count();
        assert!((classes as i64 - width as i64 / 3).abs() < 6, "{classes} classified sites in a row of {width}");
        // The correction works on the 16-bit words of the sensor, so the means are converted from
        // the normalised samples of the frame to words, a factor of 65535.
        const WORD: f64 = 65_535.0;
        let mean_of = |image: &Image, keep: &dyn Fn(Option<u8>) -> bool| -> (f64, usize) {
            let mut sum = 0.0f64;
            let mut count = 0usize;
            for y in 0..height {
                for x in 0..width {
                    let class = auto_focus_class(&pattern, x, y);
                    // A green site of the sensor is either an ordinary green of the pattern or a
                    // site that the auto-focus matrix gives a class to.
                    let green = class.is_some() || pattern.as_bytes()[(y % 6) * 6 + (x % 6)] == b'G';
                    if green && keep(class) {
                        sum += f64::from(image.get(x, y, 0).unwrap_or(0.0));
                        count += 1;
                    }
                }
            }
            (sum / count as f64 * WORD, count)
        };
        let mut engine = Engine::new();
        for prefix in ["xtrans_af", "xtrans_sample"] {
            for (suffix, value) in [("x", 0i64), ("y", 0), ("w", width as i64 - 1), ("h", height as i64 - 1)] {
                engine.prefs.insert(format!("gui_prepro.{prefix}_{suffix}"), value.to_string());
            }
        }
        engine.image = Some(img);
        // The four classes of the matrix, each measured against every other green site of the
        // frame: the largest distance names the class of the auto-focus pixels of the sensor.
        let mut distances = [0.0f64; 4];
        for (kind, distance) in distances.iter_mut().enumerate() {
            let kind = kind as u8;
            let (auto_focus, _) = mean_of(engine.image().expect("frame"), &|c| c == Some(kind));
            let (others, _) = mean_of(engine.image().expect("frame"), &|c| c != Some(kind));
            *distance = auto_focus - others;
        }
        let best = (0..4).max_by(|a, b| distances[*a].abs().total_cmp(&distances[*b].abs())).expect("four classes");
        let outcome = engine.exec_line("fix_xtrans").expect("the correction runs");
        let data = outcome.data.expect("the report is in the outcome");
        assert_eq!(data["type"].as_u64(), Some(best as u64), "the class of largest distance: {distances:?}");
        let reported: Vec<f64> = data["means"].as_array().expect("four means").iter().map(|v| v.as_f64().expect("a number")).collect();
        for (index, distance) in distances.iter().enumerate() {
            assert!((reported[index] - distance).abs() < 0.05, "class {index}: {} against {distance}", reported[index]);
        }
        assert!((data["fudge"].as_f64().expect("a correction") - distances[best]).abs() < 0.05, "{data}");
        let corrected = engine.image().expect("the corrected frame");
        let (after, count) = mean_of(corrected, &|c| c == Some(best as u8));
        assert_eq!(data["corrected"].as_u64().map(|n| n as usize), Some(count));
        let (others, _) = mean_of(corrected, &|c| c != Some(best as u8));
        assert!((after - others).abs() < 0.5, "the class settles on the other greens: {after} against {others} words");
        // Every other pixel keeps its value up to the rounding of the 16-bit words the correction
        // works on: the frame is compared with a second decode of the file, and a pixel outside the
        // class may move by one word at most.
        let fresh = astrot_io::raw::decode_raw(path).expect("the RAF decodes again");
        let mut moved = 0usize;
        let mut worst = 0.0f64;
        for y in 0..height {
            for x in 0..width {
                let (before, after) = (fresh.get(x, y, 0).unwrap_or(0.0), corrected.get(x, y, 0).unwrap_or(0.0));
                // How far the sample moved, in words of the sensor.
                let step = (f64::from(after) - f64::from(before)) * WORD;
                if auto_focus_class(&pattern, x, y) == Some(best as u8) {
                    moved += 1;
                    // The class moves away from its distance from the other greens, and saturates at
                    // the end of the scale it is pushed against: a white site of a class below the
                    // others has nowhere to go.
                    let lift = -distances[best];
                    let word = f64::from(before) * WORD;
                    let stuck = if lift > 0.0 { word > 65535.0 - 1.0 } else { word < 1.0 };
                    assert!((step - lift).abs() < 1.5 || (stuck && step.abs() < 1.5), "({x},{y}) moved by {step} words, expected {lift}");
                } else {
                    worst = worst.max(step.abs());
                }
            }
        }
        assert_eq!(moved, count);
        assert!(worst < 1.5, "a pixel outside the class moved by {worst} words");
    }

    #[test]
    fn a_parse_of_no_arguments_gives_nothing() {
        let value = parse_fix_xtrans(&[]).expect("the line parses");
        assert_eq!(value, Value::Null);
    }
}
