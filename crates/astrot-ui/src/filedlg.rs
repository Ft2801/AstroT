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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The file dialogs of the system (TStar `QFileDialog`): the dialog of Windows, of macOS and the
//! portal dialog of GNOME or KDE, with the titles and the filters of TStar
//! (`MainWindow::openFile`, `MainWindow::saveFile`, the Set Home button, the script console).

use std::path::Path;

use crate::state::BrowserMode;

/// The RAW containers TStar lists in the Open dialog when it is built with LibRaw.
const RAW_EXT: &[&str] = &[
    "cr2", "cr3", "crw", "nef", "nrw", "arw", "dng", "orf", "ori", "rw2", "raf", "pef", "ptx", "raw", "rwl", "mrw", "srw", "erf", "mef",
    "mos", "x3f", "3fr", "fff", "gpr", "kdc", "k25", "mdc", "ari", "obm", "r3d", "bay", "cap", "iiq", "eip", "srw2",
];

/// The image formats of the "All Supported" filter of `MainWindow::openFile`.
const IMAGE_EXT: &[&str] = &["fits", "fit", "tiff", "tif", "png", "jpg", "jpeg", "xisf"];

/// The filters of `MainWindow::saveFile`, in its order; the first one is the format a name without
/// an extension is saved in.
const SAVE_FILTERS: &[(&str, &[&str])] =
    &[("FITS", &["fits"]), ("XISF", &["xisf"]), ("TIFF", &["tif", "tiff"]), ("PNG", &["png"]), ("JPG", &["jpg"])];

fn base(title: &str, dir: &str) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new().set_title(title);
    if !dir.is_empty() && Path::new(dir).is_dir() { dialog.set_directory(dir) } else { dialog }
}

/// `path` with `ext` appended when it has no extension of its own.
fn with_extension(path: std::path::PathBuf, ext: &str) -> String {
    let mut path = path;
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    path.to_string_lossy().into_owned()
}

/// Shows the dialog of `mode` and returns what the user chose: several images for Open (TStar opens
/// a selection of files at once), one path otherwise, nothing when the dialog is cancelled.
pub(crate) fn run(mode: BrowserMode, title: &str, dir: &str, name: &str) -> Vec<String> {
    let dialog = base(title, dir);
    let one = |p: Option<std::path::PathBuf>| p.map(|p| p.to_string_lossy().into_owned()).into_iter().collect::<Vec<_>>();
    match mode {
        BrowserMode::Open => {
            let all: Vec<&str> = IMAGE_EXT.iter().chain(RAW_EXT).copied().collect();
            dialog
                .add_filter(crate::l10n::t("All Supported"), &all)
                .add_filter(crate::l10n::t("FITS Files"), &["fits", "fit"])
                .add_filter(crate::l10n::t("XISF Files"), &["xisf"])
                .add_filter(crate::l10n::t("TIFF Files"), &["tiff", "tif"])
                .add_filter(crate::l10n::t("Images"), &["png", "jpg", "jpeg"])
                .add_filter(crate::l10n::t("RAW Camera Files"), RAW_EXT)
                .add_filter(crate::l10n::t("All Files"), &["*"])
                .pick_files()
                .unwrap_or_default()
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect()
        }
        BrowserMode::Save => {
            let mut dialog = dialog;
            for (label, exts) in SAVE_FILTERS {
                dialog = dialog.add_filter(*label, exts);
            }
            dialog.save_file().map(|p| with_extension(p, SAVE_FILTERS[0].1[0])).into_iter().collect()
        }
        BrowserMode::Home | BrowserMode::PickDir | BrowserMode::ProjectRelink => one(dialog.pick_folder()),
        BrowserMode::PickMany => dialog
            .add_filter(crate::l10n::t("RAW Files"), RAW_EXT)
            .add_filter(crate::l10n::t("FITS Files"), &["fits", "fit", "fts"])
            .add_filter(crate::l10n::t("TIFF Files"), &["tiff", "tif"])
            .add_filter(crate::l10n::t("All Files"), &["*"])
            .pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        BrowserMode::Script => {
            one(dialog.add_filter(crate::l10n::t("Scripts"), &["ssf", "tss"]).add_filter(crate::l10n::t("All Files"), &["*"]).pick_file())
        }
        BrowserMode::JsEdit => {
            one(dialog.add_filter(crate::l10n::t("JavaScript"), &["js"]).add_filter(crate::l10n::t("All Files"), &["*"]).pick_file())
        }
        BrowserMode::JsSave => {
            let dialog = dialog.add_filter(crate::l10n::t("JavaScript"), &["js"]);
            let dialog = if name.is_empty() { dialog } else { dialog.set_file_name(name) };
            dialog.save_file().map(|p| with_extension(p, "js")).into_iter().collect()
        }
        BrowserMode::Pick => {
            let dialog = if name.is_empty() { dialog } else { dialog.set_file_name(name) };
            one(dialog.pick_file())
        }
        BrowserMode::PickSave => {
            let dialog = if name.is_empty() { dialog } else { dialog.set_file_name(name) };
            one(dialog.save_file())
        }
        BrowserMode::ProjectOpen => one(dialog.add_filter(crate::l10n::t("AstroT Workspace Project"), &["astrotproj"]).pick_file()),
        BrowserMode::ProjectSave => {
            let dialog = dialog.add_filter(crate::l10n::t("AstroT Workspace Project"), &["astrotproj"]);
            let dialog = if name.is_empty() { dialog } else { dialog.set_file_name(name) };
            dialog.save_file().map(|p| with_extension(p, "astrotproj")).into_iter().collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_without_extension_takes_the_format_of_the_first_filter() {
        let fits = with_extension(std::path::PathBuf::from("m42"), SAVE_FILTERS[0].1[0]);
        assert!(fits.ends_with("m42.fits"), "{fits}");
        let kept = with_extension(std::path::PathBuf::from("m42.tif"), "fits");
        assert!(kept.ends_with("m42.tif"), "{kept}");
    }

    #[test]
    fn the_open_filter_covers_every_format_the_loader_reads() {
        for ext in ["fits", "fit", "xisf", "tif", "tiff", "png", "jpg", "jpeg", "cr2", "nef", "arw", "dng", "raf"] {
            assert!(IMAGE_EXT.contains(&ext) || RAW_EXT.contains(&ext), "{ext}");
        }
    }
}
