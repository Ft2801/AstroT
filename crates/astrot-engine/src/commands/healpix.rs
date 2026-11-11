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
// This file implements the reading and the rendering of the sky maps of K. M.
// Gorski et al., "HEALPix: A Framework for High-Resolution Discretization and
// Fast Analysis of Data Distributed on the Sphere", ApJ 622, 759 (2005).
// Written by Ft2801 in 2026.
// -----------------------------------------------------------------------------

//! `healpix`: draw a map of the sphere, cell by cell, on a plane image.
//!
//! The command reads a map stored either as the values of an image HDU or as the first column of
//! a binary table extension, in any of the two orderings the format defines, and writes an image
//! of the whole sky or of a field of it. Every output pixel takes the value of the sky exactly at
//! its centre, which is what makes the drawing a faithful picture instead of a stamp of the cells
//! onto the grid.

use std::path::Path;

use astrot_core::{CardValue, Error, Image, Result};
use astrot_ops::healpix::{Frame, Grid, Interpolation, Map, Order, Projection, Sky};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HealpixParams {
    input: String,
    out: String,
    projection: String,
    width: usize,
    height: usize,
    /// Angular size of a pixel, in degrees, for the projections that need it.
    scale_deg: f64,
    /// Centre of the field as `lon,lat` in degrees; empty for the middle of the map.
    centre: String,
    interpolation: String,
    /// Frame of the output: the frame of the map, or the other one.
    frame: String,
    channel: usize,
    fill: f64,
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = HealpixParams {
        input: String::new(),
        out: "skymap.fit".to_string(),
        projection: String::new(),
        width: 2048,
        height: 0,
        scale_deg: 0.5,
        centre: String::new(),
        interpolation: "bilinear".to_string(),
        frame: String::new(),
        channel: 0,
        fill: 0.0,
    };
    for a in args {
        if let Some(value) = a.strip_prefix("-out=") {
            p.out = value.to_string();
        } else if let Some(value) = a.strip_prefix("-proj=") {
            p.projection = value.to_string();
        } else if let Some(value) = a.strip_prefix("-w=") {
            p.width = value.parse().map_err(|_| Error::param("healpix", format!("bad width {value}")))?;
        } else if let Some(value) = a.strip_prefix("-h=") {
            p.height = value.parse().map_err(|_| Error::param("healpix", format!("bad height {value}")))?;
        } else if let Some(value) = a.strip_prefix("-scaledeg=") {
            p.scale_deg = value.parse().map_err(|_| Error::param("healpix", format!("bad scale {value}")))?;
        } else if let Some(value) = a.strip_prefix("-center=").or_else(|| a.strip_prefix("-centre=")) {
            p.centre = value.to_string();
        } else if let Some(value) = a.strip_prefix("-interp=") {
            p.interpolation = value.to_string();
        } else if let Some(value) = a.strip_prefix("-frame=") {
            p.frame = value.to_string();
        } else if let Some(value) = a.strip_prefix("-channel=") {
            p.channel = value.parse().map_err(|_| Error::param("healpix", format!("bad channel {value}")))?;
        } else if let Some(value) = a.strip_prefix("-fill=") {
            p.fill = value.parse().map_err(|_| Error::param("healpix", format!("bad fill {value}")))?;
        } else if !a.starts_with('-') && p.input.is_empty() {
            p.input = a.clone();
        } else {
            return Err(Error::param("healpix", format!("unknown parameter {a}, aborting.")));
        }
    }
    if p.input.is_empty() {
        return Err(Error::param("healpix", "a map file is required"));
    }
    ser(&p)
}

/// The values of a map read from a FITS file.
struct MapFile {
    nside: u64,
    order: Order,
    frame: Frame,
    values: Vec<f32>,
}

/// One header word of an HDU, as text.
fn word(hdu: &astrot_fits::Hdu, key: &str) -> Option<String> {
    hdu.cards.iter().find(|c| c.key == key).map(|c| match &c.value {
        CardValue::Str(s) => s.trim().to_string(),
        CardValue::Int(v) => v.to_string(),
        CardValue::Real(v) => v.to_string(),
        CardValue::Logical(v) => v.to_string(),
        CardValue::None => String::new(),
    })
}

/// The resolution of a map from the number of its cells.
fn nside_of(count: usize) -> Option<u64> {
    let mut nside = 1u64;
    while 12 * nside * nside < count as u64 {
        nside *= 2;
    }
    if 12 * nside * nside == count as u64 { Some(nside) } else { None }
}

/// The numbers of a binary table column, read as big endian values of the given form.
fn column_values(bytes: &[u8], hdu: &astrot_fits::Hdu, row: usize, form: char) -> Result<Vec<f32>> {
    let row_bytes = *hdu.naxes.first().unwrap_or(&0);
    if row_bytes == 0 {
        return Err(Error::format("FITS", "the binary table of the map has no row size"));
    }
    let rows = hdu.naxes.get(1).copied().unwrap_or(1);
    if row >= rows {
        return Err(Error::param("healpix", format!("the map holds {} component(s), channel {row} does not exist", rows)));
    }
    let size = match form {
        'E' | 'J' => 4,
        'D' | 'K' => 8,
        'I' => 2,
        'B' => 1,
        other => return Err(Error::format("FITS", format!("unsupported column type {other} in the map"))),
    };
    let count = row_bytes / size;
    let start = hdu.data_offset + row * row_bytes;
    if start + count * size > hdu.data_offset + hdu.data_len {
        return Err(Error::format("FITS", "the binary table of the map is truncated"));
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let at = start + i * size;
        let slice = &bytes[at..at + size];
        let value = match form {
            'E' => f32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]),
            'J' => i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f32,
            'K' => i64::from_be_bytes([slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7]]) as f32,
            'D' => f64::from_be_bytes([slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7]]) as f32,
            'I' => i16::from_be_bytes([slice[0], slice[1]]) as f32,
            _ => f32::from(slice[0] as i8),
        };
        out.push(value);
    }
    Ok(out)
}

/// Read a map from a FITS file: the first extension that holds one.
fn read_map(path: &Path, channel: usize) -> Result<MapFile> {
    let bytes = std::fs::read(path).map_err(|err| Error::param("healpix", format!("could not read {}: {err}", path.display())))?;
    let hdus =
        astrot_fits::parse_hdus(&bytes).map_err(|err| Error::param("healpix", format!("{} is not a FITS file: {err}", path.display())))?;
    // The map may live in an image principal HDU or in a table extension: take the first one
    // whose keywords say what it is, and fall back to the first image.
    let table = hdus.iter().find(|h| {
        word(h, "XTENSION").is_some_and(|x| x.eq_ignore_ascii_case("BINTABLE"))
            && word(h, "PIXTYPE").is_some_and(|p| p.eq_ignore_ascii_case("HEALPIX"))
    });
    let image = hdus.iter().find(|h| h.is_image() && h.naxes.len() >= 2);
    let hdu = match (table, image) {
        (Some(t), _) => t,
        (None, Some(i)) => i,
        (None, None) => return Err(Error::format("FITS", format!("{} holds neither an image nor a HEALPix table", path.display()))),
    };
    let values = if word(hdu, "XTENSION").is_some_and(|x| x.eq_ignore_ascii_case("BINTABLE")) {
        let form = word(hdu, "TFORM1").unwrap_or_default();
        let code = form.chars().find(|c| c.is_ascii_alphabetic()).unwrap_or('E');
        column_values(&bytes, hdu, channel, code)?
    } else {
        // The values of a map are physical: the normalisation of a displayed frame would destroy
        // them, so the file is read as it stands on disk.
        let img = astrot_fits::read_image(path, astrot_fits::ReadOptions { raw_values: true, ..Default::default() })
            .map_err(|err| Error::param("healpix", format!("could not load {}: {err}", path.display())))?;

        crate::parx::collect_range(img.width() * img.height(), |i| img.get(i % img.width(), i / img.width(), 0).unwrap_or(0.0))
    };
    let nside = match word(hdu, "NSIDE").and_then(|w| w.parse::<u64>().ok()) {
        Some(n) if n > 0 => n,
        _ => nside_of(values.len()).ok_or_else(|| {
            Error::format("FITS", format!("the map holds {} values, which is not 12 nside^2 for any nside", values.len()))
        })?,
    };
    if values.len() as u64 != 12 * nside * nside {
        return Err(Error::format("FITS", format!("the map declares NSIDE={nside} but holds {} values", values.len())));
    }
    let order = word(hdu, "ORDERING").as_deref().and_then(Order::parse).unwrap_or(Order::Ring);
    let frame = word(hdu, "COORDSYS").as_deref().and_then(Frame::parse).unwrap_or(Frame::Galactic);
    Ok(MapFile { nside, order, frame, values })
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: HealpixParams = de(v)?;
    let path = e.resolve(&p.input);
    let file = read_map(&path, p.channel)?;
    let map = Map::new(file.nside, file.order, file.frame, file.values.clone())
        .ok_or_else(|| Error::format("FITS", format!("a map of nside {} cannot be opened", file.nside)))?;
    let centre = if p.centre.trim().is_empty() {
        Sky::new(0.0, 0.0)
    } else {
        let mut parts = p.centre.split(',');
        let lon: f64 =
            parts.next().and_then(|s| s.trim().parse().ok()).ok_or_else(|| Error::param("healpix", "the centre needs a longitude"))?;
        let lat: f64 =
            parts.next().and_then(|s| s.trim().parse().ok()).ok_or_else(|| Error::param("healpix", "the centre needs a latitude"))?;
        Sky::new(lon.to_radians(), lat.to_radians())
    };
    let projection = if p.projection.trim().is_empty() {
        if p.centre.trim().is_empty() { Projection::Aitoff } else { Projection::Gnomonic }
    } else {
        Projection::parse(&p.projection).ok_or_else(|| Error::param("healpix", format!("unknown projection {}", p.projection)))?
    };
    let interpolation = Interpolation::parse(&p.interpolation)
        .ok_or_else(|| Error::param("healpix", format!("unknown interpolation {}", p.interpolation)))?;
    if p.scale_deg <= 0.0 {
        return Err(Error::param("healpix", "the size of a pixel must be positive"));
    }
    let (width, height) = if p.height > 0 {
        (p.width, p.height)
    } else if projection.is_all_sky() {
        (p.width, p.width / 2)
    } else {
        (p.width, p.width)
    };
    if width == 0 || height == 0 {
        return Err(Error::param("healpix", "the output image must have a size"));
    }
    let grid = if projection.is_all_sky() {
        Grid::all_sky(projection, centre, width, height)
    } else {
        Grid::tangent(centre, p.scale_deg.to_radians(), width, height)
    };
    let out_frame = match p.frame.trim().to_ascii_lowercase().as_str() {
        "" | "map" => file.frame,
        other => Frame::parse(other).ok_or_else(|| Error::param("healpix", format!("unknown frame {other}")))?,
    };
    let samples = map.render(&grid, interpolation, out_frame);
    let mut image = Image::new(width, height, 1)?;
    for (i, value) in samples.iter().enumerate() {
        let value = if value.is_finite() { *value } else { p.fill as f32 };
        image.set(i % width, i / width, 0, value);
    }
    // The keywords of the map, so the file says where it came from, and a plain linear world
    // coordinate system when the drawing is the cylindrical one, whose geometry is linear.
    image.meta.set("PIXTYPE", CardValue::Str("HEALPIX".into()), "the source map is a HEALPix tessellation");
    image.meta.set("NSIDE", CardValue::Int(file.nside as i64), "resolution of the source map");
    image.meta.set("ORDERING", CardValue::Str(file.order.name().into()), "cell order of the source map");
    image.meta.set("COORDSYS", CardValue::Str(file.frame.name().into()), "coordinates of the source map");
    let (lon_prefix, lat_prefix) = match out_frame {
        Frame::Galactic => ("GLON", "GLAT"),
        Frame::Equatorial => ("RA--", "DEC-"),
    };
    image.meta.set("PROJNAME", CardValue::Str(projection.name().into()), "projection of the drawing");
    if projection == Projection::Carree {
        image.meta.set("CTYPE1", CardValue::Str(format!("{lon_prefix}-CAR")), "");
        image.meta.set("CTYPE2", CardValue::Str(format!("{lat_prefix}-CAR")), "");
        image.meta.set("CRPIX1", CardValue::Real(width as f64 / 2.0 + 0.5), "");
        image.meta.set("CRPIX2", CardValue::Real(height as f64 / 2.0 + 0.5), "");
        image.meta.set("CRVAL1", CardValue::Real(centre.lon.to_degrees()), "");
        image.meta.set("CRVAL2", CardValue::Real(centre.lat.to_degrees()), "");
        image.meta.set("CDELT1", CardValue::Real(-360.0 / width as f64), "");
        image.meta.set("CDELT2", CardValue::Real(180.0 / height as f64), "");
    }
    let out_path = e.resolve(&p.out);
    astrot_io::save(&out_path, &image, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })?;
    Ok(Outcome::msg(format!(
        "Healpix map: {} cells of nside {} drawn as {} on {}x{} pixels in {}",
        map.healpix.npix(),
        file.nside,
        projection.name(),
        width,
        height,
        out_path.display()
    )))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "healpix",
        aliases: &["skymap", "draw_healpix"],
        usage: "healpix map.fits [-out=skymap.fit] [-proj=aitoff|mollweide|car|tan] [-w=2048] [-h=1024] [-scaledeg=0.5] [-center=lon,lat] [-interp=bilinear|nearest] [-frame=map|gal|eq] [-channel=0] [-fill=0]",
        summary: "Draw a HEALPix sky map on a plane image",
        origins: &[Origin::Native],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// The values of a file as they stand on disk, without the normalisation of a display frame.
    fn load_raw(path: &Path) -> Image {
        astrot_fits::read_image(path, astrot_fits::ReadOptions { raw_values: true, ..Default::default() }).expect("output")
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot_healpix_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    /// A map whose value tells which cell it is, so that any mix up of the cells is visible.
    fn values_of(nside: u64) -> Vec<f32> {
        (0..(12 * nside * nside) as usize).map(|i| 100.0 + i as f32).collect()
    }

    fn write_image_map(dir: &Path, nside: u64, values: &[f32]) -> PathBuf {
        let mut img = Image::new(values.len(), 1, 1).expect("map");
        for (i, v) in values.iter().enumerate() {
            img.set(i, 0, 0, *v);
        }
        img.meta.set("PIXTYPE", CardValue::Str("HEALPIX".into()), "");
        img.meta.set("NSIDE", CardValue::Int(nside as i64), "");
        img.meta.set("ORDERING", CardValue::Str("RING".into()), "");
        img.meta.set("COORDSYS", CardValue::Str("G".into()), "");
        let path = dir.join("map.fit");
        astrot_io::save(&path, &img, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })
            .expect("save");
        path
    }

    fn number_card(key: &str, value: &str) -> String {
        format!("{key:<8}= {value:>20}")
    }

    fn text_card(key: &str, value: &str) -> String {
        format!("{key:<8}= '{value}'")
    }

    /// A FITS stream from the cards of a header and the bytes of its data.
    fn fits_block(mut cards: Vec<String>, data: &[u8]) -> Vec<u8> {
        cards.push("END".to_string());
        let mut header = String::new();
        for card in cards {
            header.push_str(&format!("{card:<80}"));
        }
        while header.len() % 2880 != 0 {
            header.push(' ');
        }
        let mut out = header.into_bytes();
        out.extend_from_slice(data);
        while out.len() % 2880 != 0 {
            out.push(0);
        }
        out
    }

    /// The same map written the way the format stores it: as a vector column of a binary table.
    fn write_table_map(dir: &Path, nside: u64, values: &[f32]) -> PathBuf {
        let primary = fits_block(
            vec![text_card("SIMPLE", "T"), number_card("BITPIX", "8"), number_card("NAXIS", "0"), text_card("EXTEND", "T")],
            &[],
        );
        let mut data = Vec::with_capacity(values.len() * 4);
        for v in values {
            data.extend_from_slice(&v.to_be_bytes());
        }
        let extension = fits_block(
            vec![
                text_card("XTENSION", "BINTABLE"),
                number_card("BITPIX", "8"),
                number_card("NAXIS", "2"),
                number_card("NAXIS1", &(values.len() * 4).to_string()),
                number_card("NAXIS2", "1"),
                number_card("PCOUNT", "0"),
                number_card("GCOUNT", "1"),
                number_card("TFIELDS", "1"),
                text_card("TTYPE1", "SIGNAL"),
                text_card("TFORM1", &format!("{}E", values.len())),
                text_card("PIXTYPE", "HEALPIX"),
                number_card("NSIDE", &nside.to_string()),
                text_card("ORDERING", "RING"),
                text_card("COORDSYS", "G"),
            ],
            &data,
        );
        let path = dir.join("table.fit");
        let mut bytes = primary;
        bytes.extend_from_slice(&extension);
        std::fs::write(&path, bytes).expect("write");
        path
    }

    #[test]
    fn the_cell_at_the_centre_of_the_field_is_the_one_that_is_drawn() {
        let dir = scratch("centre");
        let values = values_of(1);
        let path = write_image_map(&dir, 1, &values);
        let out = dir.join("out.fit");
        // The first cell of the smallest map sits at 45 degrees of longitude and 41.8103 of
        // latitude; a field of nine pixels centred there must show it in the middle.
        let mut e = crate::Engine::new();
        e.exec_line(&format!(
            "healpix {} -out={} -proj=tan -center=45,41.810314895779 -w=9 -h=9 -scaledeg=0.05 -interp=nearest -frame=map",
            path.display(),
            out.display()
        ))
        .expect("command");
        let img = load_raw(&out);
        assert_eq!((img.width(), img.height()), (9, 9));
        let centre = img.get(4, 4, 0).expect("value");
        assert!((centre - values[0]).abs() < 1e-3, "the middle of the field holds {centre}, not {}", values[0]);
        // Every pixel of the field is inside the first cell, so all of them hold it.
        for y in 0..9 {
            for x in 0..9 {
                let v = img.get(x, y, 0).expect("value");
                assert!((v - values[0]).abs() < 1e-3, "({x},{y}) holds {v}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_map_stored_as_a_binary_table_and_as_an_image_are_drawn_alike() {
        let dir = scratch("table");
        let values = values_of(2);
        let image = write_image_map(&dir, 2, &values);
        let table = write_table_map(&dir, 2, &values);
        let mut e = crate::Engine::new();
        let out_image = dir.join("from_image.fit");
        let out_table = dir.join("from_table.fit");
        for (input, out) in [(&image, &out_image), (&table, &out_table)] {
            e.exec_line(&format!("healpix {} -out={} -proj=car -w=48 -h=24 -interp=bilinear", input.display(), out.display()))
                .expect("command");
        }
        let a = load_raw(&out_image);
        let b = load_raw(&out_table);
        assert_eq!((a.width(), a.height()), (b.width(), b.height()));
        for y in 0..a.height() {
            for x in 0..a.width() {
                let (va, vb) = (a.get(x, y, 0).expect("value"), b.get(x, y, 0).expect("value"));
                assert!((va - vb).abs() < 1e-6, "({x},{y}): {va} against {vb}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_pixels_the_projection_leaves_empty_take_the_value_asked_for() {
        let dir = scratch("fill");
        let values = values_of(1);
        let path = write_image_map(&dir, 1, &values);
        let out = dir.join("out.fit");
        let mut e = crate::Engine::new();
        e.exec_line(&format!("healpix {} -out={} -proj=aitoff -w=32 -h=16 -fill=-5", path.display(), out.display())).expect("command");
        let img = load_raw(&out);
        let corner = img.get(0, 0, 0).expect("value");
        assert!((corner + 5.0).abs() < 1e-6, "the corner of the ellipse holds {corner}");
        let middle = img.get(16, 8, 0).expect("value");
        assert!(middle >= 100.0, "the middle of the ellipse holds a cell value, not {middle}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_a_map_is_refused() {
        let dir = scratch("refuse");
        let path = dir.join("not_a_map.fit");
        let mut img = Image::new(50, 1, 1).expect("image");
        img.set(0, 0, 0, 1.0);
        astrot_io::save(&path, &img, &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), ..Default::default() })
            .expect("save");
        let mut e = crate::Engine::new();
        let err =
            e.exec_line(&format!("healpix {} -out={}", path.display(), dir.join("x.fit").display())).expect_err("50 cells are not a map");
        assert!(err.to_string().contains("12 nside"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
