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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The file dialogs of the system (`QFileDialog`): the dialog of Windows, of macOS and the
//! portal dialog of GNOME or KDE, with the titles and the filters of the reference
//! (`MainWindow::openFile`, `MainWindow::saveFile`, the Set Home button, the script console).
//!
//! On macOS the panel is a sheet of the main window that answers later: a modal panel runs its own
//! event loop inside the one of the window, and an event that reaches the window meanwhile
//! aborts the application. On Linux the dialog belongs to another program (the portal of the
//! desktop, or `zenity`) and is waited for beside the window, which a desktop would otherwise call
//! not responding; where the system has neither, the browser of AstroT opens. Windows shows the
//! dialog and answers at once.

use std::path::{Path, PathBuf};

use crate::state::BrowserMode;

/// Called when a panel of macOS opens (`true`) and when it has answered (`false`): the application
/// puts the editing keys in its menu bar for that time.
pub static PANEL_HOOK: std::sync::OnceLock<fn(bool)> = std::sync::OnceLock::new();

#[cfg(target_os = "macos")]
fn panel_hook(open: bool) {
    if let Some(hook) = PANEL_HOOK.get() {
        hook(open);
    }
}

use astrot_io::raw::RAW_EXTENSIONS as RAW_EXT;

/// The image formats of the "All Supported" filter of `MainWindow::openFile`.
const IMAGE_EXT: &[&str] =
    &["fits", "fit", "fts", "fz", "tiff", "tif", "png", "jpg", "jpeg", "webp", "bmp", "jxl", "pnm", "ppm", "pgm", "xisf"];

/// The filters of `MainWindow::saveFile`, in its order; the first one is the format a name without
/// an extension is saved in.
/// WebP follows (AstroT, the export format of the reference in the one Save).
const SAVE_FILTERS: &[(&str, &[&str])] =
    &[("FITS", &["fits"]), ("XISF", &["xisf"]), ("TIFF", &["tif", "tiff"]), ("PNG", &["png"]), ("JPG", &["jpg"]), ("WebP", &["webp"])];

/// What the dialog picks.
#[derive(Clone, Copy)]
enum Kind {
    File,
    Files,
    Folder,
    Save,
}

/// The extensions of a filter. The dialogs of Linux tell `.FIT` from `.fit`, so both are asked for.
fn spellings(exts: &[&str], case_counts: bool) -> Vec<String> {
    let mut all: Vec<String> = exts.iter().map(|e| (*e).to_string()).collect();
    if case_counts {
        all.extend(exts.iter().map(|e| e.to_ascii_uppercase()).filter(|e| !exts.contains(&e.as_str())));
    }
    all
}

/// Whether the system can show a dialog. Linux has no dialog of its own: the portal of the desktop
/// shows it, else `zenity`, and without both nothing would appear. `ASTROT_FILE_BROWSER=1` asks for
/// the browser of AstroT on any system.
fn system_has_dialogs() -> bool {
    static HAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAS.get_or_init(|| {
        if std::env::var_os("ASTROT_FILE_BROWSER").is_some_and(|v| v == "1") {
            return false;
        }
        let var = |name: &str| std::env::var_os(name);
        !cfg!(target_os = "linux") || on_path("zenity", var("PATH")) || portal(&var)
    })
}

/// Whether `program` is in a folder of `path`.
fn on_path(program: &str, path: Option<std::ffi::OsString>) -> bool {
    path.is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

/// Whether the desktop has a portal that shows file dialogs: the session bus, the service and a
/// back end that offers the dialog.
fn portal(var: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    let set = |name: &str| var(name).filter(|v| !v.is_empty());
    let bus = set("DBUS_SESSION_BUS_ADDRESS").is_some() || set("XDG_RUNTIME_DIR").is_some_and(|d| Path::new(&d).join("bus").exists());
    if !bus {
        return false;
    }
    let data = set("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut folders: Vec<PathBuf> = std::env::split_paths(&data).collect();
    folders.extend(["/usr/local/share", "/usr/share"].map(PathBuf::from));
    let service = folders.iter().any(|d| d.join("dbus-1/services/org.freedesktop.portal.Desktop.service").is_file());
    let back_ends =
        set("XDG_DESKTOP_PORTAL_DIR").map(PathBuf::from).into_iter().chain(folders.iter().map(|d| d.join("xdg-desktop-portal/portals")));
    service
        && back_ends
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|files| files.flatten())
            .filter_map(|f| std::fs::read_to_string(f.path()).ok())
            .any(|text| text.contains("org.freedesktop.impl.portal.FileChooser"))
}

/// A dialog to show: its title, folder, filters and proposed name.
pub(crate) struct Spec {
    kind: Kind,
    /// The browser of AstroT that takes the place of the dialog.
    mode: BrowserMode,
    title: String,
    dir: String,
    name: String,
    filters: Vec<(String, Vec<String>)>,
    /// The extension a saved name without one takes.
    ext: Option<&'static str>,
}

impl Spec {
    fn new(kind: Kind, title: &str, dir: &str, name: &str) -> Self {
        let mode = match kind {
            Kind::File => BrowserMode::Pick,
            Kind::Files => BrowserMode::PickMany,
            Kind::Folder => BrowserMode::PickDir,
            Kind::Save => BrowserMode::PickSave,
        };
        Self { kind, mode, title: title.to_string(), dir: dir.to_string(), name: name.to_string(), filters: Vec::new(), ext: None }
    }

    fn filter(mut self, label: &str, exts: &[&str]) -> Self {
        self.filters.push((label.to_string(), spellings(exts, cfg!(target_os = "linux"))));
        self
    }

    /// The filters the dialog gets. macOS joins them all in one list of types, where "every file" is
    /// no type: the files the others leave out could not be chosen, so there are none then.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn types(&self) -> &[(String, Vec<String>)] {
        if self.filters.iter().any(|(_, exts)| exts.iter().any(|e| e == "*")) { &[] } else { &self.filters }
    }

    fn named(mut self, name: &str) -> Self {
        self.name = name.to_string();
        self
    }

    fn extension(mut self, ext: &'static str) -> Self {
        self.ext = Some(ext);
        self
    }

    fn folder(&self) -> Option<&str> {
        Some(self.dir.as_str()).filter(|d| !d.is_empty() && Path::new(d).is_dir())
    }

    /// The title, the folder and the name of the browser of AstroT, and its kind.
    pub(crate) fn browser(&self) -> (BrowserMode, String, String, String) {
        (self.mode, self.title.clone(), self.dir.clone(), self.name.clone())
    }

    pub(crate) fn paths(&self, picked: Vec<PathBuf>) -> Vec<String> {
        picked
            .into_iter()
            .map(|p| match self.ext {
                Some(ext) => with_extension(p, ext),
                None => p.to_string_lossy().into_owned(),
            })
            .collect()
    }

    #[cfg(not(target_os = "macos"))]
    fn show(self) -> Shown {
        if !system_has_dialogs() {
            return Shown::Browser(self);
        }
        if cfg!(target_os = "linux") {
            let (tx, rx) = std::sync::mpsc::channel();
            let thread = std::thread::Builder::new().name("astrot-file-dialog".into()).spawn(move || {
                let _ = tx.send(self.ask());
            });
            return match thread {
                Ok(_) => Shown::Waiting(Waiting { answer: rx }),
                Err(_) => Shown::Done(Vec::new()),
            };
        }
        Shown::Done(self.ask())
    }

    /// Shows the dialog and waits for its answer.
    #[cfg(not(target_os = "macos"))]
    fn ask(self) -> Vec<String> {
        let mut d = rfd::FileDialog::new().set_title(&self.title);
        if let Some(dir) = self.folder() {
            d = d.set_directory(dir);
        }
        for (label, exts) in &self.filters {
            d = d.add_filter(label, exts);
        }
        if !self.name.is_empty() {
            d = d.set_file_name(&self.name);
        }
        let picked: Vec<PathBuf> = match self.kind {
            Kind::File => d.pick_file().into_iter().collect(),
            Kind::Files => d.pick_files().unwrap_or_default(),
            Kind::Folder => d.pick_folder().into_iter().collect(),
            Kind::Save => d.save_file().into_iter().collect(),
        };
        self.paths(picked)
    }

    #[cfg(target_os = "macos")]
    fn show(self) -> Shown {
        use rfd::FileHandle;
        if !system_has_dialogs() {
            return Shown::Browser(self);
        }
        panel_hook(true);
        let mut d = rfd::AsyncFileDialog::new().set_title(&self.title);
        if let Some(dir) = self.folder() {
            d = d.set_directory(dir);
        }
        for (label, exts) in self.types() {
            d = d.add_filter(label, exts);
        }
        if !self.name.is_empty() {
            d = d.set_file_name(&self.name);
        }
        let all = |v: Vec<FileHandle>| v.into_iter().map(|h| h.path().to_path_buf()).collect::<Vec<_>>();
        let one = |h: Option<FileHandle>| h.map(|h| h.path().to_path_buf()).into_iter().collect::<Vec<_>>();
        let future: Answer = match self.kind {
            Kind::File => {
                let f = d.pick_file();
                Box::pin(async move { one(f.await) })
            }
            Kind::Files => {
                let f = d.pick_files();
                Box::pin(async move { all(f.await.unwrap_or_default()) })
            }
            Kind::Folder => {
                let f = d.pick_folder();
                Box::pin(async move { one(f.await) })
            }
            Kind::Save => {
                let f = d.save_file();
                Box::pin(async move { one(f.await) })
            }
        };
        Shown::Waiting(Waiting { future, spec: self })
    }
}

#[cfg(target_os = "macos")]
type Answer = std::pin::Pin<Box<dyn std::future::Future<Output = Vec<PathBuf>>>>;

/// A dialog shown: what was picked (nothing when it was cancelled), the dialog still open, or the
/// one the browser of AstroT shows because the system has none.
pub(crate) enum Shown {
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Done(Vec<String>),
    Waiting(Waiting),
    Browser(Spec),
}

/// The sheet of macOS, or the dialog of Linux, still open.
pub(crate) struct Waiting {
    #[cfg(target_os = "macos")]
    future: Answer,
    #[cfg(target_os = "macos")]
    spec: Spec,
    #[cfg(not(target_os = "macos"))]
    answer: std::sync::mpsc::Receiver<Vec<String>>,
}

impl Waiting {
    /// What was picked, once the sheet has closed.
    #[cfg(target_os = "macos")]
    pub(crate) fn poll(&mut self) -> Option<Vec<String>> {
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match self.future.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(picked) => {
                panel_hook(false);
                Some(self.spec.paths(picked))
            }
            std::task::Poll::Pending => None,
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub(crate) fn poll(&mut self) -> Option<Vec<String>> {
        match self.answer.try_recv() {
            Ok(picked) => Some(picked),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            // the dialog failed: nothing was picked
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Vec::new()),
        }
    }
}

/// The title of an image without its modified marker and the extension of the file it comes from;
/// a dot of the name itself (`M42 1.5h`) stays.
pub(crate) fn without_extension(title: &str) -> &str {
    let title = title.trim_end_matches('*').trim();
    // `M42.fit.fz` (a compressed FITS) has two
    let title = title.strip_suffix(".fz").unwrap_or(title);
    match title.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && IMAGE_EXT.iter().chain(RAW_EXT).any(|e| ext.eq_ignore_ascii_case(e)) => stem.trim(),
        _ => title,
    }
}

/// The file name proposed for an image: its title in the application without the extension it was
/// opened with, which the format chosen in the dialog replaces, and without what no file name holds.
pub(crate) fn name_for(title: &str) -> String {
    let stem = without_extension(title);
    let clean: String = stem.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    clean.trim_matches([' ', '.']).to_string()
}

/// `path` with `ext` appended when it has no extension of its own.
fn with_extension(path: PathBuf, ext: &str) -> String {
    astrot_core::paths::with_default_extension(path, ext).to_string_lossy().into_owned()
}

/// Shows the dialog of `mode`: several images for Open (the reference opens a selection of files
/// at once), one path otherwise, nothing when the dialog is cancelled.
pub(crate) fn run(mode: BrowserMode, title: &str, dir: &str, name: &str) -> Shown {
    let t = crate::l10n::t;
    let mut spec = match mode {
        BrowserMode::Open => {
            let all: Vec<&str> = IMAGE_EXT.iter().chain(RAW_EXT).copied().collect();
            Spec::new(Kind::Files, title, dir, "")
                .filter(t("All Supported"), &all)
                .filter(t("FITS Files"), &["fits", "fit", "fts", "fz"])
                .filter(t("XISF Files"), &["xisf"])
                .filter(t("TIFF Files"), &["tiff", "tif"])
                .filter(t("Images"), &["png", "jpg", "jpeg", "webp", "bmp", "jxl", "pnm", "ppm", "pgm"])
                .filter(t("RAW Camera Files"), RAW_EXT)
                .filter(t("All Files"), &["*"])
        }
        BrowserMode::Save => {
            let mut spec = Spec::new(Kind::Save, title, dir, name).extension(SAVE_FILTERS[0].1[0]);
            for (label, exts) in SAVE_FILTERS {
                spec = spec.filter(label, exts);
            }
            spec
        }
        BrowserMode::Home | BrowserMode::PickDir | BrowserMode::ProjectRelink => Spec::new(Kind::Folder, title, dir, ""),
        BrowserMode::PickMany => Spec::new(Kind::Files, title, dir, "")
            .filter(t("RAW Files"), RAW_EXT)
            .filter(t("FITS Files"), &["fits", "fit", "fts", "fz"])
            .filter(t("TIFF Files"), &["tiff", "tif"])
            .filter(t("All Files"), &["*"]),
        BrowserMode::Script => Spec::new(Kind::File, title, dir, "").filter(t("Scripts"), &["atsf", "ssf"]).filter(t("All Files"), &["*"]),
        BrowserMode::JsEdit => Spec::new(Kind::File, title, dir, "").filter(t("JavaScript"), &["js"]).filter(t("All Files"), &["*"]),
        BrowserMode::JsSave => Spec::new(Kind::Save, title, dir, name).filter(t("JavaScript"), &["js"]).extension("js"),
        BrowserMode::Pick => Spec::new(Kind::File, title, dir, name),
        BrowserMode::PickSave => Spec::new(Kind::Save, title, dir, name),
        BrowserMode::ProjectOpen => Spec::new(Kind::File, title, dir, "").filter(t("AstroT Workspace Project"), &["astrotproj"]),
        BrowserMode::ProjectSave => {
            Spec::new(Kind::Save, title, dir, name).filter(t("AstroT Workspace Project"), &["astrotproj"]).extension("astrotproj")
        }
    };
    spec.mode = mode;
    spec.show()
}

/// The Save dialog of the AAVSO export (`QFileDialog.getSaveFileName`, text files).
pub(crate) fn save_text(title: &str, name: &str) -> Shown {
    Spec::new(Kind::Save, title, "", "").named(name).filter(crate::l10n::t("Text files"), &["txt", "dat", "csv"]).show()
}

/// A Save dialog for one format (an animation, a script): `ext` added to a name without an
/// extension.
pub(crate) fn save_as_format(title: &str, name: &str, label: &str, ext: &'static str) -> Shown {
    Spec::new(Kind::Save, title, "", "").named(name).filter(label, &[ext]).extension(ext).show()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_without_extension_takes_the_format_of_the_first_filter() {
        let fits = with_extension(PathBuf::from("m42"), SAVE_FILTERS[0].1[0]);
        assert!(fits.ends_with("m42.fits"), "{fits}");
        let kept = with_extension(PathBuf::from("m42.tif"), "fits");
        assert!(kept.ends_with("m42.tif"), "{kept}");
        assert!(with_extension(PathBuf::from("M42 1.5h"), "fits").ends_with("M42 1.5h.fits"));
    }

    #[test]
    fn a_filter_shows_the_files_named_in_capitals_too() {
        assert_eq!(spellings(&["fit", "fz"], true), ["fit", "fz", "FIT", "FZ"]);
        assert_eq!(spellings(&["fit", "fz"], false), ["fit", "fz"]);
        assert_eq!(spellings(&["*"], true), ["*"]);
    }

    #[test]
    fn every_file_means_no_list_of_types() {
        let spec = Spec::new(Kind::File, "", "", "").filter("Scripts", &["ssf"]);
        assert_eq!(spec.types().len(), 1);
        assert!(spec.filter("All Files", &["*"]).types().is_empty());
    }

    /// The portal counts only with the bus of the session, its service and a back end that shows
    /// the dialog; `zenity` only where the `PATH` leads.
    #[test]
    fn the_dialogs_of_linux_are_found_by_what_is_installed() {
        let root = std::env::temp_dir().join(format!("astrot portal {}", std::process::id()));
        let (services, portals) = (root.join("dbus-1/services"), root.join("xdg-desktop-portal/portals"));
        std::fs::create_dir_all(&services).expect("folder");
        std::fs::create_dir_all(&portals).expect("folder");
        let data = root.clone().into_os_string();
        let with_bus = |name: &str| match name {
            "DBUS_SESSION_BUS_ADDRESS" => Some("unix:path=/run/user/1000/bus".into()),
            "XDG_DATA_DIRS" => Some(data.clone()),
            _ => None,
        };
        std::fs::write(services.join("org.freedesktop.portal.Desktop.service"), "").expect("file");
        std::fs::write(portals.join("wlr.portal"), "Interfaces=org.freedesktop.impl.portal.Screenshot;").expect("file");
        if !cfg!(target_os = "linux") {
            assert!(!portal(&with_bus), "no back end shows file dialogs");
        }
        std::fs::write(portals.join("gtk.portal"), "Interfaces=org.freedesktop.impl.portal.FileChooser;").expect("file");
        assert!(portal(&with_bus));
        assert!(!portal(&|name| with_bus(name).filter(|_| name != "DBUS_SESSION_BUS_ADDRESS")), "no bus");
        assert!(!on_path("zenity", Some(data.clone())) && !on_path("zenity", None));
        std::fs::write(root.join("zenity"), "").expect("file");
        assert!(on_path("zenity", Some(data.clone())));
        std::fs::remove_dir_all(&root).expect("clean");
    }

    #[test]
    fn an_image_is_saved_under_its_name() {
        for (title, name) in [
            ("M42.fit*", "M42"),
            ("NGC 7000_stretched", "NGC 7000_stretched"),
            ("Orion.CR3", "Orion"),
            ("M42.fit.fz", "M42"),
            ("M42.fts", "M42"),
            ("M42 1.5h", "M42 1.5h"),
            ("Ha/OIII: mix", "Ha_OIII_ mix"),
        ] {
            assert_eq!(name_for(title), name);
        }
        for (title, made) in [
            ("Orion.xisf", "Orion_recomposed"),
            ("Orion.FITS*", "Orion_recomposed"),
            ("Orion.fit.fz", "Orion_recomposed"),
            ("Orion.nef", "Orion_recomposed"),
            ("Orion 1.5h", "Orion 1.5h_recomposed"),
        ] {
            assert_eq!(crate::mdi::child_title(title, "_recomposed"), made);
        }
        assert_eq!(crate::mdi::unique_title("Orion.xisf"), "Orion (2)");
        assert_eq!(crate::mdi::unique_title("Orion (2)*"), "Orion (3)");
    }

    #[test]
    fn the_open_filter_covers_every_format_the_loader_reads() {
        for ext in [
            "fits", "fit", "fts", "fz", "xisf", "tif", "tiff", "png", "jpg", "jpeg", "webp", "bmp", "jxl", "pnm", "ppm", "pgm", "cr2",
            "nef", "arw", "dng", "raf",
        ] {
            assert!(IMAGE_EXT.contains(&ext) || RAW_EXT.contains(&ext), "{ext}");
        }
    }
}
