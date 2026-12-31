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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates data from LibRaw
// (https://github.com/LibRaw/LibRaw), Copyright (C) 2008-2026 LibRaw LLC,
// licensed under LGPL-2.1 or CDDL-1.0 (used here under LGPL-2.1, which
// GPL-3.0 accepts).  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Metadata, SampleFormat};

/// The extensions of the camera files that can be decoded.
pub const RAW_EXTENSIONS: &[&str] = &[
    "cr2", "cr3", "crw", "nef", "nrw", "arw", "dng", "orf", "ori", "rw2", "raf", "pef", "ptx", "raw", "rwl", "mrw", "srw", "erf", "mef",
    "mos", "x3f", "3fr", "fff", "kdc", "ari", "cap", "iiq", "srf", "sr2", "dcr", "tfr", "nkd", "dcs",
];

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
        let with = image_from_raw_with(&raw, RawOptions { black_level: true, bottom_up: false }).expect("the frame decodes");
        let without = image_from_raw_with(&raw, RawOptions { black_level: false, bottom_up: false }).expect("the frame decodes");
        let first_with = with.plane(0).expect("plane")[0];
        let first_without = without.plane(0).expect("plane")[0];
        assert!((first_with - 0.1).abs() < 1e-6, "black level subtracted: {first_with}");
        // 200 / 65535: the samples of the sensor as they are, as the conversion of the reference.
        assert!((first_without - 200.0 / 65535.0).abs() < 1e-9, "raw offset kept: {first_without}");
        // The default keeps the camera behaviour of the reference.
        let by_default = image_from_raw(&raw).expect("the frame decodes");
        // It is upright: its first row is the last one of the sensor.
        assert_eq!(by_default.plane(0).expect("plane")[2], first_with);
        assert_eq!(by_default.meta.get_str("ROWORDER"), Some("BOTTOM-UP"));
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

/// What the decoder does with the black level of the sensor. The white balance is not applied
/// here: the samples stay the ones of the sensor, the gains travel in the header (`WBRED`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawOptions {
    /// Subtract the black level of each channel and divide by the white level, for a frame shown
    /// as the camera renders it. `false` keeps the samples of the sensor as they are (the 16-bit
    /// value over 65535), which is what the conversion of the reference (`readraw_in_cfa`) writes.
    pub black_level: bool,
    /// Store the rows from the bottom of the frame up, as every image is held, and say so in
    /// `ROWORDER`; `false` keeps the rows from the top down.
    pub bottom_up: bool,
}

impl Default for RawOptions {
    fn default() -> Self {
        Self { black_level: true, bottom_up: true }
    }
}

impl RawOptions {
    /// The decoding of `convert`: the samples of the sensor, bottom-up, as `readraw_in_cfa`.
    pub const CONVERSION: Self = Self { black_level: false, bottom_up: true };
}

/// `LibRaw::identify` table of the Canon sensors: raw width, raw height, left margin, top
/// margin, width decrement, height decrement. The visible area of a Canon frame is the one of
/// this table whenever the size of the raw frame is in it.
const CANON_MARGINS: &[[usize; 6]] = &[
    [1944, 1416, 0, 0, 48, 0],
    [2144, 1560, 4, 8, 52, 2],
    [2224, 1456, 48, 6, 0, 2],
    [2376, 1728, 12, 6, 52, 2],
    [2672, 1968, 12, 6, 44, 2],
    [3152, 2068, 64, 12, 0, 0],
    [3160, 2344, 44, 12, 4, 4],
    [3344, 2484, 4, 6, 52, 6],
    [3516, 2328, 42, 14, 0, 0],
    [3596, 2360, 74, 12, 0, 0],
    [3744, 2784, 52, 12, 8, 12],
    [3944, 2622, 30, 18, 6, 2],
    [3948, 2622, 42, 18, 0, 2],
    [3984, 2622, 76, 20, 0, 2],
    [4032, 2656, 112, 44, 10, 0],
    [4104, 3048, 48, 12, 24, 12],
    [4116, 2178, 4, 2, 0, 0],
    [4152, 2772, 192, 12, 0, 0],
    [4160, 3124, 104, 11, 8, 65],
    [4176, 3062, 96, 17, 8, 0],
    [4192, 3062, 96, 17, 24, 0],
    [4312, 2876, 22, 18, 0, 2],
    [4352, 2850, 144, 46, 0, 0],
    [4352, 2874, 62, 18, 0, 0],
    [4476, 2954, 90, 34, 0, 0],
    [4480, 3348, 12, 10, 36, 12],
    [4480, 3366, 80, 50, 0, 0],
    [4496, 3366, 80, 50, 12, 0],
    [4768, 3516, 96, 16, 0, 0],
    [4832, 3204, 62, 26, 0, 0],
    [4832, 3228, 62, 51, 0, 0],
    [5108, 3349, 98, 13, 0, 0],
    [5120, 3318, 142, 45, 62, 0],
    [5280, 3528, 72, 52, 0, 0],
    [5344, 3516, 142, 51, 0, 0],
    [5344, 3584, 126, 100, 0, 2],
    [5344, 3950, 98, 18, 0, 0],
    [5360, 3516, 158, 51, 0, 0],
    [5568, 3708, 72, 38, 0, 0],
    [5632, 3710, 96, 17, 0, 0],
    [5712, 3774, 62, 20, 10, 2],
    [5792, 3804, 158, 51, 0, 0],
    [5920, 3950, 122, 80, 2, 0],
    [6096, 4051, 76, 35, 0, 0],
    [6096, 4056, 72, 34, 0, 0],
    [6288, 4056, 264, 36, 0, 0],
    [6384, 4224, 120, 44, 0, 0],
    [6880, 4544, 136, 42, 0, 0],
    [6888, 4546, 146, 48, 0, 0],
    [7128, 4732, 144, 72, 0, 0],
    [8896, 5920, 160, 64, 0, 0],
    [6192, 4152, 160, 120, 0, 0],
    [6192, 4060, 168, 52, 24, 8],
    [6188, 4120, 154, 96, 12, 0],
    [8480, 5650, 258, 162, 0, 0],
    [5376, 3574, 258, 162, 0, 0],
    [6160, 4144, 128, 120, 0, 0],
];

/// The visible area as `(left, top, width, height)`: the LibRaw table for a Canon sensor it
/// knows, the crops of the decoder otherwise.
fn visible_area(raw: &rawloader::RawImage) -> Option<(usize, usize, usize, usize)> {
    if raw.clean_make.eq_ignore_ascii_case("Canon") && raw.cpp == 1 {
        let hit = CANON_MARGINS.iter().find(|m| m[0] == raw.width && m[1] == raw.height);
        if let Some(&[_, _, left, top, wdec, hdec]) = hit
            && raw.width > left + wdec
            && raw.height > top + hdec
        {
            return Some((left, top, raw.width - left - wdec, raw.height - top - hdec));
        }
    }
    let [top, right, bottom, left] = raw.crops;
    if raw.width <= left + right || raw.height <= top + bottom {
        return None;
    }
    Some((left, top, raw.width - left - right, raw.height - top - bottom))
}

/// `estimate_pixel_pitch` of the reference: the width of the sensor format over the width of
/// the frame, in micrometres rounded to 0.01. The format is the one LibRaw gives the Canon
/// bodies (`setCanonBodyFeatures`); for other makers the pitch stays unknown.
fn pixel_pitch(raw: &rawloader::RawImage, width: usize) -> Option<f32> {
    if !raw.clean_make.eq_ignore_ascii_case("Canon") || width == 0 {
        return None;
    }
    let upper = raw.clean_model.to_ascii_uppercase();
    let compact: String = upper.chars().filter(char::is_ascii_alphanumeric).collect();
    let model = compact.trim_start_matches("EOS");
    const FULL_FRAME: &[&str] = &[
        "1DS",
        "1DSMARKII",
        "1DSMARKIII",
        "1DX",
        "1DXMARKII",
        "1DXMARKIII",
        "1DC",
        "5D",
        "5DMARKII",
        "5DMARKIII",
        "5DMARKIV",
        "5DS",
        "5DSR",
        "6D",
        "6DMARKII",
    ];
    const APS_H: &[&str] = &["1D", "1DMARKII", "1DMARKIIN", "1DMARKIII", "1DMARKIV"];
    /// The mirrorless bodies with a full frame sensor: they also write frames cropped to the
    /// smaller format, so the width of the frame does not give their pitch.
    const MIRRORLESS: &[(&str, f32)] = &[
        ("R", 5.36),
        ("RP", 5.76),
        ("R1", 6.0),
        ("R3", 6.0),
        ("R5", 4.39),
        ("R5C", 4.39),
        ("R5MARKII", 4.39),
        ("R6", 6.56),
        ("R6MARKII", 6.0),
        ("R6MARKIII", 5.17),
        ("R8", 6.0),
    ];
    if let Some((_, pitch)) = MIRRORLESS.iter().find(|(name, _)| *name == model) {
        return Some(*pitch);
    }
    let sensor_mm = if FULL_FRAME.contains(&model) {
        36.0f32
    } else if APS_H.contains(&model) {
        28.7
    } else if upper.starts_with("EOS") {
        22.3
    } else {
        return None;
    };
    let pitch = sensor_mm / width as f32 * 1000.0;
    Some((pitch * 100.0).round() / 100.0)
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
    let (left, top, w, h) = visible_area(raw).ok_or_else(|| Error::format("RAW", "the active area of the frame is empty"))?;
    let cpp = raw.cpp;
    // A 16-bit sample of the sensor: as it is over 65535, or with the black level of its
    // channel removed and the white level divided out.
    let sample = |value: f32, channel: usize| -> f32 {
        if !opts.black_level {
            return (value / 65535.0).clamp(0.0, 1.0);
        }
        let black = f32::from(raw.blacklevels[channel.min(3)]);
        let white = f32::from(raw.whitelevels[channel.min(3)]);
        let span = if white > black { white - black } else { 65535.0 - black };
        // Without the black level the offset keeps the whole scale of the sensor.
        if span <= 0.0 {
            return 0.0;
        }
        ((value - black) / span).clamp(0.0, 1.0)
    };
    // The components of a pixel are next to each other in the sensor data, in planes in the image.
    let mut data = vec![0.0f32; w * h * cpp];
    crate::parx::chunks_mut_enum(&mut data[..], w, |i, row| {
        let (c, y) = (i / h, i % h);
        // `readraw_in_cfa` copies the rows from the last one of the visible area up.
        let y = if opts.bottom_up { h - 1 - y } else { y };
        let from = ((top + y) * raw.width + left) * cpp + c;
        match &raw.data {
            rawloader::RawImageData::Integer(v) => {
                row.iter_mut().zip(v[from..].iter().step_by(cpp)).for_each(|(o, v)| *o = sample(f32::from(*v), c));
            }
            rawloader::RawImageData::Float(v) => {
                row.iter_mut().zip(v[from..].iter().step_by(cpp)).for_each(|(o, v)| *o = sample(*v, c));
            }
        }
    });
    let mut img = Image::from_planar(w, h, cpp, data)?;
    let mut meta = Metadata { source_format: Some(SampleFormat::U16), ..Metadata::default() };
    if cpp == 1 {
        // The reference stores the pattern of the sensor in `BAYERPAT`, as a FITS header would.
        // The pattern of the first pixel of the visible area, read from the top as LibRaw does.
        // A monochrome sensor has none.
        let grid = raw.cfa.is_valid();
        if grid {
            meta.set("BAYERPAT", astrot_core::CardValue::Str(cfa_name(&raw.cfa.shift(left, top))), "Bayer pattern of the sensor");
        }
        if grid && opts.bottom_up {
            meta.set("XBAYROFF", astrot_core::CardValue::Int(0), "X offset of Bayer array");
            meta.set("YBAYROFF", astrot_core::CardValue::Int(0), "Y offset of Bayer array");
        }
    }
    if opts.bottom_up {
        meta.set("ROWORDER", astrot_core::CardValue::Str("BOTTOM-UP".into()), "Order of the rows in image array");
        meta.row_order = astrot_core::RowOrder::BottomUp;
        // `readraw_in_cfa`: a RAW frame is one exposure without binning.
        meta.set("XBINNING", astrot_core::CardValue::Int(1), "Camera binning mode");
        meta.set("YBINNING", astrot_core::CardValue::Int(1), "Camera binning mode");
        meta.set("STACKCNT", astrot_core::CardValue::Int(1), "Stack frames");
    }
    if let Some(pitch) = pixel_pitch(raw, w) {
        meta.set("XPIXSZ", astrot_core::CardValue::Real(f64::from(pitch)), "[um] Pixel X axis size");
        meta.set("YPIXSZ", astrot_core::CardValue::Real(f64::from(pitch)), "[um] Pixel Y axis size");
    }
    let instrument = format!("{} {}", raw.clean_make.trim(), raw.clean_model.trim());
    meta.set("INSTRUME", astrot_core::CardValue::Str(instrument.trim().to_string()), "Instrument name");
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
    let bytes = astrot_core::disk::read(path).map_err(|e| Error::io(path, e))?;
    let raw = decode_any(&bytes).map_err(|why| Error::format("RAW", format!("{}: {why}", path.display())))?;
    let mut img = image_from_raw_with(&raw, opts)?;
    crate::exif::shooting_cards(&bytes, &mut img.meta);
    if opts.bottom_up
        && let Some(name) = path.file_name()
    {
        img.meta.set("FILENAME", astrot_core::CardValue::Str(name.to_string_lossy().into_owned()), "");
    }
    Ok(img)
}

/// The frame of a camera file. The first decoder keeps the area and the levels of the cameras it
/// knows; the files it refuses (CR3, compressed RAF, the cameras from 2018 on) go to the second.
fn decode_any(bytes: &[u8]) -> Result<rawloader::RawImage, String> {
    rawloader::decode(&mut std::io::Cursor::new(bytes)).or_else(|first| {
        let file = rawler::rawsource::RawSource::new_from_shared_vec(std::sync::Arc::new(bytes.to_vec()));
        let raw = match rawler::decode(&file, &rawler::decoders::RawDecodeParams::default()) {
            Ok(raw) => raw,
            // The first decoder knows the camera and says what is wrong with the file.
            Err(_) => return Err(raw_reason(&first.to_string())),
        };
        from_rawler(raw).ok_or_else(|| raw_reason("Couldn't find a decoder"))
    })
}

/// The frame of the second decoder in the terms of the first: the active area as crops, the
/// levels of the four colours, the pattern of the first pixel of the sensor.
fn from_rawler(raw: rawler::RawImage) -> Option<rawloader::RawImage> {
    use rawler::rawimage::{RawImageData, RawPhotometricInterpretation as Kind};
    let level = |v: f32| v.round().clamp(0.0, 65535.0) as u16;
    let pattern = match &raw.photometric {
        Kind::Cfa(config) if raw.cpp == 1 => config.cfa.name.clone(),
        _ => String::new(),
    };
    if ![0, 4, 36].contains(&pattern.len()) || !pattern.chars().all(|c| "RGBE".contains(c)) {
        return None;
    }
    let crops = raw.active_area.or(raw.crop_area).map_or([0; 4], |a| {
        let (right, bottom) = (a.p.x + a.d.w, a.p.y + a.d.h);
        [a.p.y, raw.width.saturating_sub(right), raw.height.saturating_sub(bottom), a.p.x]
    });
    Some(rawloader::RawImage {
        make: raw.make,
        model: raw.model,
        clean_make: raw.clean_make,
        clean_model: raw.clean_model,
        width: raw.width,
        height: raw.height,
        cpp: raw.cpp,
        wb_coeffs: raw.wb_coeffs,
        whitelevels: raw.whitelevel.as_bayer_array().map(level),
        blacklevels: raw.blacklevel.as_bayer_array().map(level),
        xyz_to_cam: raw.xyz_to_cam,
        cfa: rawloader::CFA::new(&pattern),
        crops,
        blackareas: Vec::new(),
        orientation: rawloader::Orientation::Normal,
        data: match raw.data {
            RawImageData::Integer(v) => rawloader::RawImageData::Integer(v),
            RawImageData::Float(v) => rawloader::RawImageData::Float(v),
        },
    })
}

/// The reason of a RAW the decoder refused: a camera it has no decoder for is named as such,
/// without the request of the decoder library to send it samples.
fn raw_reason(text: &str) -> String {
    // An unknown camera, and a decoder that gave up on broken data, say the same to the user;
    // the decoder's own request to file a bug report is for its developers, not for them.
    if text.contains("Couldn't find a decoder") || text.contains("Caught a panic") {
        return "the camera of this file is not supported, or the file is damaged".to_string();
    }
    let text = text.trim_start_matches("RawLoaderError: ").trim_matches('"');
    text.lines().filter(|l| !l.contains("file a bug") && !l.contains("submit samples")).collect::<Vec<_>>().join(" ").trim().to_string()
}

/// Decode RAW bytes, as when the file cannot be read twice.
pub fn decode_raw_bytes(bytes: &[u8]) -> Result<Image, Error> {
    let raw = decode_any(bytes).map_err(|why| Error::format("RAW", why))?;
    let mut img = image_from_raw(&raw)?;
    crate::exif::shooting_cards(bytes, &mut img.meta);
    Ok(img)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const TOP: RawOptions = RawOptions { black_level: true, bottom_up: false };

    /// A camera the decoder does not know is named as such, the other reasons stay readable.
    #[test]
    fn a_refused_raw_says_why_in_plain_words() {
        let unknown = "RawLoaderError: \"Couldn't find a decoder for this file.\nPlease submit samples at https://example.org\"";
        assert_eq!(raw_reason(unknown), "the camera of this file is not supported, or the file is damaged");
        assert_eq!(raw_reason("RawLoaderError: \"bad header\""), "bad header");
        let panic = "Caught a panic while decoding.\nPlease file a bug with a sample file at https://example.org/issues";
        assert_eq!(raw_reason(panic), "the camera of this file is not supported, or the file is damaged");
        assert_eq!(raw_reason("RawLoaderError: \"short read\nPlease file a bug at https://example.org\""), "short read");
    }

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
        let img = image_from_raw_with(&synthetic(), TOP).unwrap();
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

    /// The three colours of a pixel are next to each other in a linear frame, each goes to its plane.
    #[test]
    fn a_linear_colour_frame_keeps_its_channels_apart() {
        let mut raw = synthetic();
        raw.cpp = 3;
        raw.crops = [1, 0, 0, 1];
        raw.data = rawloader::RawImageData::Integer((0..48).map(|i| 100 + (i / 3) as u16 * 10 + (i % 3) as u16 * 300).collect());
        let img = image_from_raw_with(&raw, TOP).unwrap();
        assert_eq!((img.width(), img.height(), img.channels()), (3, 3, 3));
        for c in 0..3 {
            for (i, v) in img.plane(c).unwrap().iter().enumerate() {
                let pixel = (1 + i / 3) * 4 + 1 + i % 3;
                let want = (pixel * 10 + c * 300) as f32 / 900.0;
                assert!((v - want).abs() < 1e-6, "{c} {i}: {v} {want}");
            }
        }
    }

    #[test]
    fn the_crops_of_the_active_area_are_taken_off() {
        let mut raw = synthetic();
        raw.crops = [1, 1, 1, 1];
        let img = image_from_raw_with(&raw, TOP).unwrap();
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

    /// The second decoder gives the same frame as the first for a file that both read.
    #[test]
    fn the_two_decoders_give_the_same_frame() {
        for bytes in [&include_bytes!("../tests/data/synthetic_rggb.dng")[..], include_bytes!("../tests/data/synthetic_xtrans.dng")] {
            let file = rawler::rawsource::RawSource::new_from_slice(bytes);
            let second = from_rawler(rawler::decode(&file, &Default::default()).unwrap()).unwrap();
            for opts in [RawOptions::default(), RawOptions::CONVERSION] {
                let (a, b) = (image_from_raw_with(&decode_any(bytes).unwrap(), opts).unwrap(), image_from_raw_with(&second, opts).unwrap());
                assert_eq!((a.width(), a.height(), a.meta.bayer_pattern()), (b.width(), b.height(), b.meta.bayer_pattern()));
                assert!(a.data() == b.data());
            }
        }
    }

    /// A full frame mirrorless Canon is not taken for one with the smaller sensor.
    #[test]
    fn the_pixels_of_the_mirrorless_canon_bodies_are_known() {
        let mut raw = synthetic();
        raw.clean_make = "Canon".into();
        for (model, width, pitch) in
            [("EOS R6", 5496, 6.56), ("EOS R5 Mark II", 5088, 4.39), ("EOS R7", 6984, 3.19), ("EOS 6D", 5496, 6.55)]
        {
            raw.clean_model = model.into();
            assert_eq!(pixel_pitch(&raw, width), Some(pitch), "{model}");
        }
    }

    /// A monochrome sensor has no pattern: its frame is not taken for a colour one.
    #[test]
    fn a_monochrome_sensor_has_no_pattern() {
        let mut raw = synthetic();
        raw.cfa = rawloader::CFA::new("");
        assert_eq!(image_from_raw(&raw).unwrap().meta.get_str("BAYERPAT"), None);
    }

    #[test]
    fn a_file_that_is_not_a_raw_is_refused() {
        let err = decode_raw_bytes(b"not a raw file at all").expect_err("no decoder");
        assert!(err.to_string().contains("RAW"), "{err}");
        assert!(!is_raw_ext("fit") && is_raw_ext("CR2") && is_raw_ext("dng"));
    }
}
