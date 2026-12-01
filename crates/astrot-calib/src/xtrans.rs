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

use astrot_core::{Error, Result};

/// User preferences used when the camera model is not in the engine's supported-camera table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XtransPreferences {
    /// Auto-focus rectangle `[x, y, width, height]`.
    pub autofocus: [i64; 4],
    /// Sampling rectangle `[x, y, width, height]`.
    pub sample: [i64; 4],
}

/// The two rectangles selected for the camera and whether the preference path was used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XtransBoxes {
    pub autofocus: [i64; 4],
    pub sample: [i64; 4],
    pub unknown_camera: bool,
}

/// Pixels represented in the same sample domain the engine sees in its image buffer.
#[derive(Debug)]
pub enum PixelBuffer<'a> {
    Words(&'a mut [u16]),
    Floats(&'a mut [f32]),
}

/// Summary of one successful correction.
#[derive(Debug, Clone, PartialEq)]
pub struct XtransReport {
    pub auto_focus_type: usize,
    pub correction: f32,
    pub corrected_pixels: usize,
    pub mean_other: f32,
    pub mean_auto_focus: f32,
    pub class_corrections: [f32; 4],
    pub boxes: XtransBoxes,
}

const SUPPORTED: [(&str, [i64; 4], [i64; 4]); 6] = [
    ("Fujifilm X-T1", [1480, 997, 1972, 1313], [1992, 990, 2048, 2048]),
    ("Fujifilm X-T2", [1510, 504, 3009, 3019], [1992, 990, 2048, 2048]),
    ("Fujifilm X-T20", [1510, 504, 3009, 3019], [1992, 990, 2048, 2048]),
    ("Fujifilm X-Pro2", [1510, 504, 3009, 3019], [1992, 990, 2048, 2048]),
    ("Fujifilm X-E3", [1510, 504, 3009, 3019], [1992, 990, 2048, 2048]),
    ("Fujifilm X-H1", [1510, 504, 3009, 3019], [1992, 990, 2048, 2048]),
];

/// the engine's repeating auto-focus matrix. Digits identify the four auto-focus classes, `G` is
/// a normal green photosite, and `-` is a red or blue photosite.
const AF_MATRIX: &[u8; 72] = b"G0-G0-G3-G3---G--GG1-G1-G0-G0---G--GG2-G2-G1-G1---G--GG3-G3-G2-G2---G--G";

fn unsupported(reason: impl Into<String>) -> Error {
    Error::Unsupported { op: "fix_xtrans".to_string(), reason: reason.into() }
}

/// Resolve the camera rectangles with the engine's known-model table and preference fallback.
pub fn resolve_boxes(instrument: &str, width: usize, height: usize, preferences: XtransPreferences) -> Result<XtransBoxes> {
    if width == 0 || height == 0 {
        return Err(unsupported("The image dimensions must be non-zero."));
    }
    if let Some((_, autofocus, sample)) = SUPPORTED.iter().find(|(name, _, _)| name.eq_ignore_ascii_case(instrument)) {
        return Ok(XtransBoxes { autofocus: *autofocus, sample: *sample, unknown_camera: false });
    }
    if preferences.autofocus[2] == 0 || preferences.autofocus[3] == 0 {
        return Err(unsupported("No information available in preferences."));
    }
    if preferences.sample[2] > width as i64 || preferences.sample[3] > height as i64 {
        return Err(unsupported("Sample box cannot be bigger than the image."));
    }
    if preferences.autofocus[2] > width as i64 || preferences.autofocus[3] > height as i64 {
        return Err(unsupported("AF box cannot be bigger than the image."));
    }
    let sample = if preferences.sample[2] != 0 && preferences.sample[3] != 0 {
        preferences.sample
    } else {
        [0, 0, width as i64 - 1, height as i64 - 1]
    };
    Ok(XtransBoxes { autofocus: preferences.autofocus, sample, unknown_camera: true })
}

/// `set_af_matrix`: rotate the twelve-row matrix until the first 36 CFA characters agree.
fn parse_af_matrix(pattern: &str) -> Option<[[u8; 6]; 12]> {
    let pattern = pattern.as_bytes();
    if pattern.len() < 36 {
        return None;
    }
    for offset in (0..36).step_by(6) {
        let matches = (0..36).all(|j| {
            let p = pattern[j];
            let m = AF_MATRIX[j + offset];
            if p == b'G' { m != b'-' } else { m == b'-' }
        });
        if matches {
            let mut matrix = [[0u8; 6]; 12];
            for k in 0..72 {
                let source = if k < 72 - offset { k + offset } else { k + offset - 72 };
                matrix[k / 6][k % 6] = AF_MATRIX[source];
            }
            return Some(matrix);
        }
    }
    None
}

fn pixel_type(autofocus: &[i64; 4], x: i64, y: i64, matrix: &[[u8; 6]; 12]) -> u8 {
    let Some(x_end) = autofocus[0].checked_add(autofocus[2]) else { return b'X' };
    let Some(y_end) = autofocus[1].checked_add(autofocus[3]) else { return b'X' };
    if x >= autofocus[0] && x <= x_end && y >= autofocus[1] && y <= y_end {
        matrix[(y.rem_euclid(12)) as usize][(x.rem_euclid(6)) as usize]
    } else {
        b'X'
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Kind {
    other_sum: f64,
    other_count: u64,
    autofocus_sum: f64,
    autofocus_count: u64,
}

#[derive(Debug, Clone, Copy)]
struct KindMeans {
    others: [f32; 4],
    autofocus: [f32; 4],
    corrections: [f32; 4],
    best_kind: usize,
}

fn checked_len(width: usize, height: usize) -> Result<usize> {
    width.checked_mul(height).ok_or_else(|| unsupported("Image dimensions overflow."))
}

fn sample_end(start: i64, length: i64, extent: usize) -> Result<i64> {
    let end = start.checked_add(length).ok_or_else(|| unsupported("Sampling rectangle coordinates overflow."))?;
    Ok(end.min(i64::try_from(extent - 1).map_err(|_| unsupported("Image dimensions exceed supported coordinates."))?))
}

fn collect_kinds<F>(mut value_at: F, width: usize, height: usize, boxes: XtransBoxes, matrix: &[[u8; 6]; 12]) -> Result<[Kind; 4]>
where
    F: FnMut(usize) -> f64,
{
    let sample = boxes.sample;
    let x0 = sample[0].max(0);
    let y0 = sample[1].max(0);
    let x1 = sample_end(sample[0], sample[2], width)?;
    let y1 = sample_end(sample[1], sample[3], height)?;
    let mut kinds = [Kind::default(); 4];
    if x0 > x1 || y0 > y1 {
        return Err(unsupported("Failed to sample enough pixels for AF type 0."));
    }
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = (y as usize) * width + x as usize;
            let value = value_at(i);
            match pixel_type(&boxes.autofocus, x, y, matrix) {
                b'G' => {
                    for kind in &mut kinds {
                        kind.other_count += 1;
                        kind.other_sum += value;
                    }
                }
                pixel @ b'0'..=b'3' => {
                    let auto_focus_kind = (pixel - b'0') as usize;
                    for (index, kind) in kinds.iter_mut().enumerate() {
                        if index == auto_focus_kind {
                            kind.autofocus_count += 1;
                            kind.autofocus_sum += value;
                        } else {
                            kind.other_count += 1;
                            kind.other_sum += value;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Ok(kinds)
}

fn means_and_choice(kinds: &[Kind; 4]) -> Result<KindMeans> {
    let mut others = [0.0f32; 4];
    let mut autofocus = [0.0f32; 4];
    let mut corrections = [0.0f32; 4];
    let mut best_kind = 0usize;
    let mut best_correction = 0.0f32;
    for (i, kind) in kinds.iter().enumerate() {
        if kind.other_count == 0 || kind.autofocus_count == 0 {
            return Err(unsupported(format!("Failed to sample enough pixels for AF type {i}.")));
        }
        // the engine stores each mean in float after accumulating the sums in double.
        others[i] = (kind.other_sum / kind.other_count as f64) as f32;
        autofocus[i] = (kind.autofocus_sum / kind.autofocus_count as f64) as f32;
        corrections[i] = autofocus[i] - others[i];
        if corrections[i].abs() > best_correction.abs() {
            best_correction = corrections[i];
            best_kind = i;
        }
    }
    Ok(KindMeans { others, autofocus, corrections, best_kind })
}

fn flip_rows<T>(pixels: &mut [T], width: usize, height: usize) {
    for y in 0..height / 2 {
        let (lo, hi) = pixels.split_at_mut((height - 1 - y) * width);
        lo[y * width..(y + 1) * width].swap_with_slice(&mut hi[..width]);
    }
}

/// Deterministic stochastic rounding for the integer correction. the engine seeds its PRNG from
/// system entropy, so the exact WORDs receiving the extra unit are not reproducible upstream.
fn round_correction(value: f32, seed: &mut u64) -> i32 {
    let base = value.trunc() as i32;
    let fraction = (value - base as f32).abs();
    let mut state = *seed;
    state ^= state >> 12;
    state ^= state << 25;
    state ^= state >> 27;
    *seed = state;
    let random = ((state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f64) / ((1u64 << 24) as f64);
    let extra = i32::from(random < f64::from(fraction));
    if value < 0.0 { base - extra } else { base + extra }
}

fn adjust_word(value: u16, correction: i32) -> u16 {
    if correction >= 0 {
        value.saturating_sub(correction.min(i32::from(u16::MAX)) as u16)
    } else {
        value.saturating_add(correction.saturating_neg().min(i32::from(u16::MAX)) as u16)
    }
}

/// Apply the engine's X-Trans auto-focus correction to a single Bayer/CFA plane.
///
/// `bottom_up` is the engine's effective row-order preference. In the WORD path, the pixel-wise
/// dither is deterministic here; the engine seeds that dither from entropy.
pub fn correct_pixels(
    mut pixels: PixelBuffer<'_>,
    width: usize,
    height: usize,
    pattern: &str,
    boxes: XtransBoxes,
    bottom_up: bool,
) -> Result<XtransReport> {
    let n = checked_len(width, height)?;
    if n == 0 {
        return Err(unsupported("The image dimensions must be non-zero."));
    }
    let matrix = parse_af_matrix(pattern).ok_or_else(|| unsupported("This CFA pattern cannot be handled by fix_xtrans_ac."))?;
    let (others, autofocus, corrections, best_kind, corrected_pixels) = match &mut pixels {
        PixelBuffer::Floats(input) => {
            if input.len() != n {
                return Err(unsupported("The pixel buffer does not match the image dimensions."));
            }
            let mut work = input.to_vec();
            if bottom_up {
                flip_rows(&mut work, width, height);
            }
            let kinds = collect_kinds(|i| f64::from(work[i]), width, height, boxes, &matrix)?;
            let means = means_and_choice(&kinds)?;
            let selected = b'0' + means.best_kind as u8;
            let correction = means.corrections[means.best_kind];
            use std::sync::atomic::{AtomicUsize, Ordering};
            let corrected = AtomicUsize::new(0);
            crate::parx::chunks_mut_enum(&mut work, width, |y, row| {
                let mut local = 0usize;
                for x in 0..width {
                    if pixel_type(&boxes.autofocus, x as i64, y as i64, &matrix) == selected {
                        row[x] -= correction;
                        local += 1;
                    }
                }
                corrected.fetch_add(local, Ordering::Relaxed);
            });
            let corrected = corrected.into_inner();
            if bottom_up {
                flip_rows(&mut work, width, height);
            }
            input.copy_from_slice(&work);
            (means.others, means.autofocus, means.corrections, means.best_kind, corrected)
        }
        PixelBuffer::Words(input) => {
            if input.len() != n {
                return Err(unsupported("The pixel buffer does not match the image dimensions."));
            }
            let mut work = input.to_vec();
            if bottom_up {
                flip_rows(&mut work, width, height);
            }
            let kinds = collect_kinds(|i| f64::from(work[i]), width, height, boxes, &matrix)?;
            let means = means_and_choice(&kinds)?;
            let selected = b'0' + means.best_kind as u8;
            let correction = means.corrections[means.best_kind];
            let mut seed = 0x9E37_79B9_7F4A_7C15u64;
            let mut corrected = 0usize;
            crate::parx::simd(|| {
                for y in 0..height {
                    for x in 0..width {
                        if pixel_type(&boxes.autofocus, x as i64, y as i64, &matrix) == selected {
                            let i = y * width + x;
                            work[i] = adjust_word(work[i], round_correction(correction, &mut seed));
                            corrected += 1;
                        }
                    }
                }
            });
            if bottom_up {
                flip_rows(&mut work, width, height);
            }
            input.copy_from_slice(&work);
            (means.others, means.autofocus, means.corrections, means.best_kind, corrected)
        }
    };
    Ok(XtransReport {
        auto_focus_type: best_kind,
        correction: corrections[best_kind],
        corrected_pixels,
        mean_other: others[best_kind],
        mean_auto_focus: autofocus[best_kind],
        class_corrections: corrections,
        boxes,
    })
}

/// Apply the correction to plane zero of a calibration master, as `prepro_prepare_hook` does.
pub fn correct_master_plane(
    pixels: &mut [f32],
    width: usize,
    height: usize,
    pattern: &str,
    boxes: XtransBoxes,
    bottom_up: bool,
) -> Result<XtransReport> {
    correct_pixels(PixelBuffer::Floats(pixels), width, height, pattern, boxes, bottom_up)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn pattern() -> String {
        AF_MATRIX[..36].iter().map(|&c| if c == b'-' { 'R' } else { 'G' }).collect()
    }

    fn boxes(size: usize) -> XtransBoxes {
        let end = i64::try_from(size - 1).unwrap();
        XtransBoxes { autofocus: [0, 0, end, end], sample: [0, 0, end, end], unknown_camera: true }
    }

    #[test]
    fn the_camera_table_and_preference_fallback_match_the_reference() {
        let p = XtransPreferences { autofocus: [3, 4, 10, 20], sample: [0; 4] };
        let chosen = resolve_boxes("Nikon Z6", 100, 100, p).unwrap();
        assert_eq!(chosen.autofocus, p.autofocus);
        assert_eq!(chosen.sample, [0, 0, 99, 99]);
        assert!(chosen.unknown_camera);
        let known = resolve_boxes("fujifilm x-t2", 100, 100, XtransPreferences::default()).unwrap();
        assert_eq!(known.autofocus, [1510, 504, 3009, 3019]);
        assert_eq!(known.sample, [1992, 990, 2048, 2048]);
        assert!(!known.unknown_camera);
    }

    #[test]
    fn preference_boxes_are_validated_without_overflow() {
        let prefs = XtransPreferences { autofocus: [0, 0, 101, 50], sample: [0; 4] };
        assert!(resolve_boxes("unknown", 100, 100, prefs).unwrap_err().to_string().contains("AF box cannot be bigger"));
        let prefs = XtransPreferences { autofocus: [0, 0, 20, 20], sample: [0, 0, 101, 2] };
        assert!(resolve_boxes("unknown", 100, 100, prefs).unwrap_err().to_string().contains("Sample box cannot be bigger"));
        let prefs = XtransPreferences { autofocus: [i64::MAX, 0, 20, 20], sample: [0; 4] };
        let resolved = resolve_boxes("unknown", 100, 100, prefs).unwrap();
        let mut plane = vec![0.5f32; 100 * 100];
        let err = correct_master_plane(&mut plane, 100, 100, &pattern(), resolved, false).unwrap_err();
        assert!(err.to_string().contains("Failed to sample"));
    }

    #[test]
    fn float_pixels_of_the_largest_class_are_corrected() {
        let m = parse_af_matrix(&pattern()).unwrap();
        let mut pixels: Vec<f32> = (0..36 * 36)
            .map(|i| if pixel_type(&[0, 0, 35, 35], (i % 36) as i64, (i / 36) as i64, &m) == b'2' { 0.6 } else { 0.5 })
            .collect();
        let report = correct_master_plane(&mut pixels, 36, 36, &pattern(), boxes(36), false).unwrap();
        assert_eq!(report.auto_focus_type, 2);
        assert!(report.corrected_pixels > 0);
        for (i, value) in pixels.iter().enumerate() {
            let (x, y) = (i % 36, i / 36);
            assert!((*value - 0.5).abs() < 1e-6, "sample ({x}, {y}) = {value}");
        }
    }

    #[test]
    fn word_pixels_keep_the_source_integer_semantics() {
        let m = parse_af_matrix(&pattern()).unwrap();
        let mut pixels: Vec<u16> = (0..36 * 36)
            .map(|i| if pixel_type(&[0, 0, 35, 35], (i % 36) as i64, (i / 36) as i64, &m) == b'2' { 40_000 } else { 32_768 })
            .collect();
        let report = correct_pixels(PixelBuffer::Words(&mut pixels), 36, 36, &pattern(), boxes(36), false).unwrap();
        assert_eq!(report.auto_focus_type, 2);
        for (i, &value) in pixels.iter().enumerate() {
            let (x, y) = (i % 36, i / 36);
            assert!((i32::from(value) - 32_768).abs() <= 1, "sample ({x}, {y}) = {value}");
        }
    }

    #[test]
    fn bottom_up_data_is_flipped_for_pattern_matching_and_restored() {
        let m = parse_af_matrix(&pattern()).unwrap();
        let mut pixels = vec![0.5f32; 36 * 36];
        let source_row = 36 - 1 - 6;
        for x in 0..36 {
            pixels[source_row * 36 + x] = if pixel_type(&[0, 0, 35, 35], x as i64, 6, &m) == b'2' { 0.8 } else { 0.5 };
        }
        let before = pixels.clone();
        let report = correct_master_plane(&mut pixels, 36, 36, &pattern(), boxes(36), true).unwrap();
        assert_eq!(report.auto_focus_type, 2);
        assert_ne!(before, pixels);
        assert!(pixels[source_row * 36 + 1] < 0.8);
        assert!((pixels[source_row * 36] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn non_xtrans_patterns_and_empty_classes_are_refused() {
        let resolved = boxes(36);
        let mut pixels = vec![0.5f32; 36 * 36];
        let err = correct_master_plane(&mut pixels, 36, 36, "RGGB", resolved, false).unwrap_err();
        assert!(err.to_string().contains("This CFA pattern cannot be handled"));
        let small = XtransBoxes { autofocus: [0, 0, 0, 0], sample: [0, 0, 2, 2], unknown_camera: true };
        let err = correct_master_plane(&mut pixels, 36, 36, &pattern(), small, false).unwrap_err();
        assert!(err.to_string().contains("Failed to sample enough pixels"));
    }

    #[test]
    fn buffer_size_is_checked_before_mutation() {
        let mut pixels = vec![0.5f32; 12];
        let before = pixels.clone();
        let err = correct_master_plane(&mut pixels, 36, 36, &pattern(), boxes(36), true).unwrap_err();
        assert!(err.to_string().contains("pixel buffer does not match"));
        assert_eq!(pixels, before);
    }

    #[test]
    fn an_unused_class_does_not_partially_change_the_image() {
        let mut pixels = vec![0.5f32; 36 * 36];
        let before = pixels.clone();
        let boxes = XtransBoxes { autofocus: [0, 0, 0, 0], sample: [0, 0, 0, 0], unknown_camera: true };
        let err = correct_master_plane(&mut pixels, 36, 36, &pattern(), boxes, false).unwrap_err();
        assert!(err.to_string().contains("Failed to sample enough pixels"));
        assert_eq!(pixels, before);
    }
}
