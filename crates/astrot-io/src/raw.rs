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

use astrot_core::{Error, Image, Metadata, SampleFormat};

/// The extension of a file the reference recognises as a RAW file. The first
/// block is verbatim the Open dialog filter of TStar with HAVE_LIBRAW
/// (`MainWindow.cpp:2206`, `*.cr2 *.cr3 ...`); the second block adds the
/// formats that LibRaw/rawloader handle and TStar/this app also accept
/// (Sony `srf/sr2`, Kodak `dcr`, Leaf `tfr`, Nikon `nkd`, Kodak `dcs` and
/// Kodak `dcr` reach further than TStar filter).
pub const RAW_EXTENSIONS: &[&str] = &[
    // TStar RAW filter (35 extensions).
    "cr2", "cr3", "crw", "nef", "nrw", "arw", "dng", "orf", "ori", "rw2", "raf", "pef", "ptx", "raw", "rwl", "mrw", "srw", "erf", "mef",
    "mos", "x3f", "3fr", "fff", "gpr", "kdc", "k25", "mdc", "ari", "obm", "r3d", "bay", "cap", "iiq", "eip", "srw2",
    // additional rawloader-supported camera formats.
    "srf", "sr2", "dcr", "tfr", "nkd", "dcs",
];

/// Microtest for the Open RAW extension filter.
#[cfg(test)]
mod ext_tests {
    #[test]
    fn tstar_raw_open_filter_is_covered() {
        // Extension list accepted by the Open RAW dialog of TStar.
        let extensions = [
            "cr2", "cr3", "crw", "nef", "nrw", "arw", "dng", "orf", "ori", "rw2", "raf", "pef", "ptx", "raw", "rwl", "mrw", "srw", "erf",
            "mef", "mos", "x3f", "3fr", "fff", "gpr", "kdc", "k25", "mdc", "ari", "obm", "r3d", "bay", "cap", "iiq", "eip", "srw2",
        ];
        for e in extensions {
            assert!(super::is_raw_ext(e), "{e}");
            assert!(super::is_raw_ext(&e.to_ascii_uppercase()), "{e}");
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod option_tests {
    use super::*;

    fn image(blacklevels: [u16; 4], whitelevels: [u16; 4]) -> rawloader::RawImage {
        rawloader::RawImage {
            make: "Test".into(),
            model: "Camera".into(),
            clean_make: "Test".into(),
            clean_model: "Camera".into(),
            xyz_to_cam: [[1.0; 3]; 4],
            blackareas: Default::default(),
            orientation: rawloader::Orientation::Normal,
            width: 2,
            height: 2,
            cpp: 1,
            wb_coeffs: [0.0, 0.0, 0.0, 0.0],
            data: rawloader::RawImageData::Integer(vec![200, 300, 400, 500]),
            blacklevels,
            whitelevels,
            cfa: rawloader::CFA::new("RGGB"),
            crops: [0, 0, 0, 0],
        }
    }

    /// `black_level = false` keeps the offsets of the sensor: the same frame decodes brighter,
    /// so a frame whose black level is to be measured later does not lose its pedestal.
    #[test]
    fn the_black_level_option_keeps_the_sensor_offsets() {
        let raw = image([100, 100, 100, 100], [1100, 1100, 1100, 1100]);
        let with = image_from_raw_with(&raw, RawOptions { black_level: true }).expect("the frame decodes");
        let without = image_from_raw_with(&raw, RawOptions { black_level: false }).expect("the frame decodes");
        let first_with = with.plane(0).expect("plane")[0];
        let first_without = without.plane(0).expect("plane")[0];
        assert!((first_with - 0.1).abs() < 1e-6, "black level subtracted: {first_with}");
        // 200 / 1100: the offset stays, the white level of the sensor is still divided out.
        assert!((first_without - 200.0 / 1100.0).abs() < 1e-6, "raw offset kept: {first_without}");
        assert!(first_without > first_with, "the frame without the black level is brighter");
        // The default keeps the camera behaviour of the reference.
        let by_default = image_from_raw(&raw).expect("the frame decodes");
        assert_eq!(by_default.plane(0).expect("plane")[0], first_with);
        // The pattern travels in the header in both cases.
        assert_eq!(with.meta.get_str("BAYERPAT"), Some("RGGB"));
        assert_eq!(without.meta.get_str("BAYERPAT"), Some("RGGB"));
    }
}

/// `true` when the extension names a RAW file.
pub fn is_raw_ext(ext: &str) -> bool {
    RAW_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

/// The name of the colour filter array as the header of a converted frame carries it.
fn cfa_name(cfa: &rawloader::CFA) -> String {
    cfa.name.clone()
}

/// The samples of a frame, whatever the numeric type the decoder used.
enum Samples {
    Integer(Vec<u16>),
    Float(Vec<f32>),
}

impl Samples {
    fn at(&self, i: usize) -> f32 {
        match self {
            Samples::Integer(v) => f32::from(v[i]),
            Samples::Float(v) => v[i],
        }
    }
}

/// What the decoder does with the black level of the sensor. The white balance is not applied
/// here: the samples stay the ones of the sensor, the gains travel in the header (`WBRED`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawOptions {
    /// Subtract the black level of each channel before dividing by the white level (the camera
    /// level, which is what the reference does). `false` keeps the raw offsets and divides by
    /// the white level only, for a frame whose black level is to be measured later.
    pub black_level: bool,
}

impl Default for RawOptions {
    fn default() -> Self {
        Self { black_level: true }
    }
}

/// Decode the pixels of a raw image into the single channel (Bayer frame) or the three channels
/// of a camera that delivers RGB, normalised to [0, 1].
pub fn image_from_raw(raw: &rawloader::RawImage) -> Result<Image, Error> {
    image_from_raw_with(raw, RawOptions::default())
}

/// [`image_from_raw`] with explicit decoder options.
pub fn image_from_raw_with(raw: &rawloader::RawImage, opts: RawOptions) -> Result<Image, Error> {
    if raw.cpp == 0 || raw.cpp > 3 {
        return Err(Error::unsupported("RAW", format!("{} components per pixel", raw.cpp)));
    }
    let [top, right, bottom, left] = raw.crops;
    if raw.width <= left + right || raw.height <= top + bottom {
        return Err(Error::format("RAW", "the active area of the frame is empty"));
    }
    let (w, h) = (raw.width - left - right, raw.height - top - bottom);
    let cpp = raw.cpp;
    // A 16-bit sample of the sensor, after the black level of its channel is removed and the
    // white level divided out.
    let sample = |value: f32, channel: usize| -> f32 {
        let black = if opts.black_level { f32::from(raw.blacklevels[channel.min(3)]) } else { 0.0 };
        let white = f32::from(raw.whitelevels[channel.min(3)]);
        let span = if white > black { white - black } else { 65535.0 - black };
        // Without the black level the offset keeps the whole scale of the sensor.
        if span <= 0.0 {
            return 0.0;
        }
        ((value - black) / span).clamp(0.0, 1.0)
    };
    let samples = match &raw.data {
        rawloader::RawImageData::Integer(v) => Samples::Integer(v.clone()),
        rawloader::RawImageData::Float(v) => Samples::Float(v.clone()),
    };
    let mut data = Vec::with_capacity(w * h * cpp);
    for y in 0..h {
        let row = (top + y) * raw.width;
        for x in 0..w {
            let px = row + left + x;
            for c in 0..cpp {
                let i = px * cpp + c;
                data.push(sample(samples.at(i), if cpp == 3 { c } else { 0 }));
            }
        }
    }
    let mut img = Image::from_planar(w, h, cpp, data)?;
    let mut meta = Metadata { source_format: Some(SampleFormat::U16), ..Metadata::default() };
    if cpp == 1 {
        // The reference stores the pattern of the sensor in `BAYERPAT`, as a FITS header would.
        meta.set("BAYERPAT", astrot_core::CardValue::Str(cfa_name(&raw.cfa)), "Bayer pattern of the sensor");
    }
    let instrument = format!("{} {}", raw.clean_make.trim(), raw.clean_model.trim());
    meta.set("INSTRUME", astrot_core::CardValue::Str(instrument.trim().to_string()), "camera");
    meta.set("CAMERA", astrot_core::CardValue::Str(raw.clean_model.trim().to_string()), "camera model");
    if raw.wb_coeffs[0].is_finite() && raw.wb_coeffs[1].is_finite() && raw.wb_coeffs[2].is_finite() {
        // Kept for the white balance of the frame; `convert` applies none by itself.
        meta.set("WBRED", astrot_core::CardValue::Real(f64::from(raw.wb_coeffs[0])), "white balance, red");
        meta.set("WBGREEN", astrot_core::CardValue::Real(f64::from(raw.wb_coeffs[1])), "white balance, green");
        meta.set("WBBLUE", astrot_core::CardValue::Real(f64::from(raw.wb_coeffs[2])), "white balance, blue");
    }
    img.meta = meta;
    Ok(img)
}

/// Decode a RAW file from disk.
pub fn decode_raw(path: &std::path::Path) -> Result<Image, Error> {
    decode_raw_with(path, RawOptions::default())
}

/// [`decode_raw`] with explicit decoder options.
pub fn decode_raw_with(path: &std::path::Path, opts: RawOptions) -> Result<Image, Error> {
    let raw = rawloader::decode_file(path).map_err(|e| Error::format("RAW", format!("{}: {e}", path.display())))?;
    image_from_raw_with(&raw, opts)
}

/// Decode RAW bytes, as when the file cannot be read twice.
pub fn decode_raw_bytes(bytes: &[u8]) -> Result<Image, Error> {
    let mut cursor = std::io::Cursor::new(bytes);
    let raw = rawloader::decode(&mut cursor).map_err(|e| Error::format("RAW", e.to_string()))?;
    image_from_raw(&raw)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn synthetic() -> rawloader::RawImage {
        // 4x4 RGGB, black 100, white 1000: the red pixel at the origin is mid grey, the green
        // beside it sits at the white level.
        let mut data = vec![100u16; 16];
        data[0] = 550;
        data[1] = 1000;
        rawloader::RawImage {
            make: "TestMake".into(),
            model: "TestModel".into(),
            clean_make: "TestMake".into(),
            clean_model: "TestModel".into(),
            width: 4,
            height: 4,
            cpp: 1,
            wb_coeffs: [2.0, 1.0, 1.5, f32::NAN],
            data: rawloader::RawImageData::Integer(data),
            blacklevels: [100, 100, 100, 100],
            whitelevels: [1000, 1000, 1000, 1000],
            xyz_to_cam: [[1.0, 0.0, 0.0]; 4],
            cfa: rawloader::CFA::new("RGGB"),
            crops: [0, 0, 0, 0],
            blackareas: Vec::new(),
            orientation: rawloader::Orientation::Normal,
        }
    }

    #[test]
    fn a_bayer_frame_is_normalised_and_keeps_its_pattern() {
        let img = image_from_raw(&synthetic()).unwrap();
        assert_eq!((img.width(), img.height(), img.channels()), (4, 4, 1));
        let d = img.data();
        assert!((d[0] - 0.5).abs() < 1e-6, "{}", d[0]);
        assert!((d[1] - 1.0).abs() < 1e-6, "{}", d[1]);
        assert!((d[2] - 0.0).abs() < 1e-6, "{}", d[2]);
        assert_eq!(img.meta.bayer_pattern(), Some("RGGB"));
        assert_eq!(img.meta.get_str("INSTRUME"), Some("TestMake TestModel"));
        assert_eq!(img.meta.get_f64("WBRED"), Some(2.0));
        assert_eq!(img.meta.source_format, Some(SampleFormat::U16));
    }

    #[test]
    fn the_crops_of_the_active_area_are_taken_off() {
        let mut raw = synthetic();
        raw.crops = [1, 1, 1, 1];
        let img = image_from_raw(&raw).unwrap();
        assert_eq!((img.width(), img.height()), (2, 2));
        // The pixel at (1, 1) of the sensor is the first of the active area.
        assert!((img.data()[0] - 0.0).abs() < 1e-6);
        raw.crops = [0, 4, 0, 0];
        assert!(image_from_raw(&raw).is_err());
    }

    #[test]
    fn a_real_raw_file_is_decoded() {
        let bytes = include_bytes!("../tests/data/synthetic_rggb.dng");
        let img = decode_raw_bytes(bytes).unwrap();
        assert_eq!((img.width(), img.height(), img.channels()), (96, 64, 1));
        assert_eq!(img.meta.bayer_pattern(), Some("RGGB"));
        let d = img.data();
        assert!(d.iter().all(|v| (0.0..=1.0).contains(v)));
        // The gradient of the fixture reaches both ends of the scale after black removal: its
        // samples run from 505 to 3702 with a black level of 256 and a white level of 4095.
        let max = d.iter().cloned().fold(f32::MIN, f32::max);
        let min = d.iter().cloned().fold(f32::MAX, f32::min);
        assert!((max - (3702.0 - 256.0) / (4095.0 - 256.0)).abs() < 1e-4, "{max}");
        assert!((min - (505.0 - 256.0) / (4095.0 - 256.0)).abs() < 1e-4, "{min}");
    }

    #[test]
    fn a_real_raw_file_with_an_xtrans_grid_is_decoded() {
        let bytes = include_bytes!("../tests/data/synthetic_xtrans.dng");
        let img = decode_raw_bytes(bytes).expect("the X-Trans DNG decodes");
        assert_eq!((img.width(), img.height(), img.channels()), (96, 60, 1));
        let pattern = img.meta.bayer_pattern().unwrap_or_default();
        assert_eq!(pattern.len(), 36, "{pattern}");
        let canonical = "RBGBRGGGRGGBGGBGGRBRGRBGGGBGGRGGRGGB";
        assert_eq!(pattern, canonical);
        assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn a_file_that_is_not_a_raw_is_refused() {
        let err = decode_raw_bytes(b"not a raw file at all").expect_err("no decoder");
        assert!(err.to_string().contains("RAW"), "{err}");
        assert!(!is_raw_ext("fit") && is_raw_ext("CR2") && is_raw_ext("dng"));
    }
}
