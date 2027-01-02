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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! What an empty text box shows in grey: an example of what goes in it, so nobody has to guess the
//! format of a row. The examples are values the commands accept as they are.

use astrot_engine::{Param, ParamKind};

/// A folder with frames, as the system writes it.
pub const FOLDER: &str = if cfg!(windows) { r"D:\Astro\M42" } else { "/home/astro/M42" };

/// The folder that holds the ones of the objects.
const ARCHIVE: &str = if cfg!(windows) { r"D:\Astro" } else { "/home/astro" };

/// The rows of single commands, before [`BY_KEY`]: `(commands, key, example)`.
const BY_COMMAND: &[(&[&str], &str, &str)] = &[
    (&["hips_fetch"], "out", "reference.fit"),
    (&["batch_process"], "out", FOLDER),
    (&["batch_process"], "steps", "steps.ssf"),
    (&["surface_mosaic"], "out", "mosaic.fit"),
    (&["surface_mosaic"], "files", "panel_1.tif\npanel_2.tif"),
    (&["export_web"], "file", "M42.jpg"),
    (&["split"], "files", "red\ngreen\nblue"),
    (&["split"], "prefix", "M42"),
    (&["fits_bundle"], "files", "light_001.fit\nlight_002.fit"),
    (&["hdr"], "files", "M42_10s.fit\nM42_60s.fit"),
    (&["convert_raw_fits"], "files", "IMG_0001.CR2\nIMG_0002.CR2"),
    (&["conesearch"], "out", "stars.csv"),
    (&["jsonmetadata"], "out", "M42.json"),
    (&["histogram"], "out", "histogram.svg"),
    (&["seqheader"], "out", "header.csv"),
    (&["seqheader"], "keys", "EXPTIME GAIN"),
    (&["link"], "out", FOLDER),
    (&["link", "import"], "name", "lights"),
    (&["import"], "from", "jupiter.ser"),
    (&["header_import", "copy_astrometry"], "from", "M42_solved.fit"),
    (&["catsearch", "show"], "name", "M42"),
    (&["inspector"], "name", "corners"),
    (&["mask_select", "checkpoint_save"], "name", "stars"),
    (&["get"], "words", "core.extension"),
    (&["set"], "words", "core.extension=.fits"),
    (&["getref"], "words", "lights_"),
    (&["light_period"], "args", "night1.csv night2.csv"),
    (&["solar_objects"], "out", "objects.csv"),
    (&["moving_objects"], "args", "-folder=night"),
    (&["moving_report"], "args", "report -observer=Smith -design=Reflector -aperture=0.2"),
    (&["light_curve"], "words", "lights_ 0 -at=512,384 -refat=640,200"),
    (&["setcompress"], "words", "1 -type=rice 16"),
    (&["setmem"], "words", "0.8"),
    (&["stat"], "words", "main"),
    (&["find_hot"], "file", "hot_pixels"),
    (&["cosme", "cosme_cfa", "seqcosme", "seqcosme_cfa"], "file", "hot_pixels.lst"),
    (&["makepsf"], "file", "psf.fit"),
    (&["icctool"], "file", "AdobeRGB1998.icc"),
    (&["astrobin_export"], "bias", "50"),
    (&["astrobin_export"], "filters", "Ha=4655"),
    (&["show"], "file", "objects.csv"),
    (&["table"], "file", "table.csv"),
    (&["tstar_icc"], "file", "AdobeRGB1998.icc"),
    (&["dither_analysis"], "file", "r_lights_.seq"),
    (&["calibrate"], "target", "lights_"),
    (&["cd", "ls"], "path", FOLDER),
    (&["newproject"], "path", "M42"),
    (&["load"], "path", "M42.fit"),
    (&["savebmp"], "path", "M42.bmp"),
    (&["savejpg"], "path", "M42.jpg"),
    (&["savejxl"], "path", "M42.jxl"),
    (&["savepng"], "path", "M42.png"),
    (&["savepnm"], "path", "M42.ppm"),
    (&["savetif", "savetif32", "savetif8", "savetif16"], "path", "M42.tif"),
    (&["savexisf"], "path", "M42.xisf"),
    (&["merge", "seqmerge_cfa"], "seqs", "night1_\nnight2_"),
    (&["annotate_objects"], "dir", FOLDER),
    (&["open_project"], "dir", FOLDER),
    (&["catquery", "psf_viewer"], "out", "stars.csv"),
    (&["findstar"], "out", "stars.lst"),
    (&["saturation"], "curve", "0.0:1.2,0.5:1.0,1.0:1.2"),
    (&["wavescale_dark_enhance"], "mask", "dust_mask.fit"),
    (&["seqrl", "seqsb", "seqwiener"], "stop", "0.002"),
    (&["isophote"], "model", "model.fit"),
    (&["isophote"], "residual", "residual.fit"),
    (&["isophote"], "table", "isophotes.csv"),
    (&["isophote"], "wedge", "45,20"),
    (&["magnitude_measure"], "region", "200,200,150,150"),
    (&["mask_shapes"], "type", "binary"),
    (&["save"], "path", "M42_final"),
    (&["seqapplyreg"], "flat", "master_flat.fit"),
];

/// The rows that mean the same in every command.
const BY_KEY: &[(&str, &str)] = &[
    ("alpha", "3000"),
    ("area", "100 100 800 600"),
    ("arguments", "M42 0.5"),
    ("at", "512,384"),
    ("b_filter", "Baader B"),
    ("bg", "50,50,100,100"),
    ("bias", "master_bias.fit"),
    ("bitdepth", "32"),
    ("blue", "blue.fit"),
    ("bortle", "4"),
    ("bundle", "Galaxies"),
    ("bw", "0.1"),
    ("caldwell", ARCHIVE),
    ("cat", "gaia"),
    ("catalog", "gaia"),
    ("catfile", "stars.csv"),
    ("channels", "1,2,3"),
    ("command", "stack"),
    ("comment", "Focal length in mm"),
    ("csv", "statistics.csv"),
    ("dark", "master_dark.fit"),
    ("darks", "30"),
    ("dat", "profile.dat"),
    ("date", "2026-08-12T21:30:00"),
    ("dec", "-5.39"),
    ("dest", FOLDER),
    ("dir", FOLDER),
    ("dist", "pcc.csv"),
    ("disto_file", "distortion.fit"),
    ("expression", "$M42$ * 1.2"),
    ("extref", "reference.fit"),
    ("fields", "M42,83.82,-5.39"),
    ("file", "M42.fit"),
    ("filename", "M42.fit"),
    ("files", "a.fit\nb.fit"),
    ("filter_background", "80%"),
    ("filter_fwhm", "80%"),
    ("filter_nbstars", "80%"),
    ("filter_quality", "80%"),
    ("filter_round", "80%"),
    ("filters", "-filter-fwhm=80% -filter-round=0.7"),
    ("flat", "master_flat.fit"),
    ("flatdarks", "20"),
    ("flats", "30"),
    ("fnumber", "4.0"),
    ("focal", "530"),
    ("folder", FOLDER),
    ("fr", "0.05"),
    ("frames_dir", FOLDER),
    ("frames_files", "light_001.fit"),
    ("from", "100,200"),
    ("fwhm", "2.10"),
    ("g_filter", "Baader G"),
    ("gdstep", "0.0005"),
    ("green", "green.fit"),
    ("gw", "0.7"),
    ("ha", "ha.fit"),
    ("hi", "0.8"),
    ("ic", ARCHIVE),
    ("image", "signature.png"),
    ("iters", "10"),
    ("key", "FOCALLEN"),
    ("limitmag", "15"),
    ("line1", "Ha"),
    ("line2", "OIII"),
    ("lo", "0.2"),
    ("loadpsf", "psf.fit"),
    ("marginasec", "30"),
    ("marginpx", "50"),
    ("mask", "mask.fit"),
    ("master", ARCHIVE),
    ("matrix", "0.9,0.0,0.1,0.6,0.0,0.7"),
    ("messier", ARCHIVE),
    ("mid", "512,384"),
    ("ml_version", "4"),
    ("model", "model.onnx"),
    ("mono_sensor", "Sony IMX571"),
    ("name", "M42"),
    ("ngc", ARCHIVE),
    ("obscode", "598"),
    ("oiii", "oiii.fit"),
    ("op.comment", "Focal length in mm"),
    ("op.key", "FOCALLEN"),
    ("op.value", "530"),
    ("osc_filter", "Optolong L-Pro"),
    ("osc_lpf", "UV/IR cut"),
    ("osc_sensor", "Sony IMX571"),
    ("out", "result.fit"),
    ("outdir", FOLDER),
    ("phase", "phase"),
    ("pixelsize", "3.76"),
    ("prefix", "M42_"),
    ("profile", "printer.icc"),
    ("r_filter", "Baader R"),
    ("ra", "83.82"),
    ("radius", "1.5"),
    ("range_b", "0.1,0.6,0.1"),
    ("range_c", "0.1,0.6,0.1"),
    ("range_g", "0.1,0.6,0.1"),
    ("range_l", "0.1,0.6,0.1"),
    ("range_r", "0.1,0.6,0.1"),
    ("range_rgbk", "0.1,0.6,0.1"),
    ("range_s", "0.1,0.6,0.1"),
    ("red", "red.fit"),
    ("ref_image", "M31_reference.fit"),
    ("reference", "reference.fit"),
    ("roi", "200,200,150,150"),
    ("rw", "0.2"),
    ("savepsf", "psf.fit"),
    ("script", "my_script.py"),
    ("search", "M31_night1.fit, M31_night2.fit"),
    ("seq", "lights_"),
    ("sequence", "lights_"),
    ("sequencename", "lights_"),
    ("signature", "signature.png"),
    ("sii", "sii.fit"),
    ("sqm", "21.30"),
    ("suffix", "_final"),
    ("target", "light_001.fit"),
    ("title", "M42"),
    ("to", "800,200"),
    ("trix", "120"),
    ("value", "530"),
    ("version", "1.4.0"),
    ("white_ref", "G2V"),
    ("x", "distance"),
];

/// An example for the row `key` of the window of `command`.
pub fn of(command: &str, key: &str) -> Option<&'static str> {
    let own = BY_COMMAND.iter().find(|(commands, k, _)| *k == key && commands.contains(&command)).map(|t| t.2);
    own.or_else(|| BY_KEY.iter().find(|(k, _)| *k == key).map(|t| t.1))
}

/// The grey text of the row of a parameter: its default when it has one, or an example.
pub fn of_param(command: &str, p: &Param) -> String {
    let default = match p.kind {
        ParamKind::Text { default, .. } if !default.is_empty() => Some(default),
        _ => None,
    };
    default.or_else(|| of(command, p.key)).map(shown).unwrap_or_default()
}

/// `example` with the words that tell it from a value already typed.
pub fn shown(example: &str) -> String {
    let form = if example.contains('\n') { "For example:\n%1" } else { "for example %1" };
    crate::l10n::t(form).replace("%1", example)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_empty_text_row_shows_an_example() {
        let engine = astrot_engine::Engine::new();
        let mut bare = Vec::new();
        for spec in engine.commands() {
            let name = spec.name;
            for p in spec.params {
                if matches!(p.kind, ParamKind::Text { .. } | ParamKind::Path { .. }) && of_param(name, p).is_empty() {
                    bare.push(format!("{name} {}", p.key));
                }
            }
        }
        assert!(bare.is_empty(), "{bare:?}");
    }
}
