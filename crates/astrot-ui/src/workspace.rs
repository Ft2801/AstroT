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

//! The workspace projects of the Project menu (TStar `MainWindow.cpp`, "Workspace Project"):
//! every image window with its undo and redo history saved as snapshots in
//! `<project root>/<name>_data`, the descriptor in a `.astrotproj` file, and the whole workspace
//! restored from it. New, Open, Save, Save As, Close and Delete ask the same questions as TStar
//! (save the changes of the open project, close the images with unsaved changes, confirm the
//! deletion). The state of the open project lives in the `project.*` preferences of the engine,
//! which the scripts (`project_save`, `checkpoint_save`) share.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::app::AstroTApp;
use crate::msgbox::{Answer, MessageBox, Topic};
use crate::session::{LogLevel, Snapshot};
use crate::state::{BrowserMode, WindowKind};

/// What the Project menu asked for, carried through the questions that come before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectStep {
    New,
    /// Open: the file dialog comes once the open project is saved or discarded.
    Open,
    /// The project file chosen in the dialog.
    OpenFile(String),
    Close,
    /// The project picked in the list of Delete (the name of its `_data` folder).
    Delete(String),
    /// The exit of the application, once the project is saved.
    Exit,
}

impl ProjectStep {
    /// The reason TStar gives in "Workspace project modified".
    fn reason(&self) -> &'static str {
        match self {
            ProjectStep::New => "before creating a new project",
            ProjectStep::Open | ProjectStep::OpenFile(_) => "before opening another project",
            ProjectStep::Close => "before closing project",
            ProjectStep::Delete(_) => "before deleting project",
            ProjectStep::Exit => "before exiting the application",
        }
    }
}

/// The descriptor written for one image window.
struct ViewSave {
    title: String,
    source: Option<PathBuf>,
    /// (snapshot file, image, mask)
    files: Vec<(String, astrot_core::Image, Option<Vec<f32>>)>,
    current: String,
    undo: Vec<String>,
    undo_labels: Vec<String>,
    redo: Vec<String>,
    redo_labels: Vec<String>,
    history: Vec<String>,
    modified: bool,
    rect: [f32; 4],
    shaded: bool,
    maximized: bool,
    display: Value,
}

/// TStar `sanitizeProjectComponent`.
fn sanitize(input: &str) -> String {
    let mut out: String = input.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim().to_string();
    if out.is_empty() { "item".to_string() } else { out }
}

/// The name of a project file: its base name, `workspace` when it has none.
fn stem_of(file: &Path) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if stem.is_empty() { "workspace".to_string() } else { stem }
}

/// `path` relative to `base` when it lies under it, otherwise its file name.
fn relative_to(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .map(|r| r.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// A snapshot of a buffer: a float FITS kept in the row order of the image (TStar `.tsnap`).
fn write_snapshot(path: &Path, image: &astrot_core::Image) -> astrot_core::Result<()> {
    astrot_io::save(
        path,
        image,
        &astrot_io::SaveOptions {
            format: Some(astrot_io::FileFormat::Fits),
            sample: astrot_core::SampleFormat::F32,
            flip_rows: image.meta.display_top_down,
            ..Default::default()
        },
    )
}

/// The mask of a snapshot, beside it as a mono float FITS.
fn mask_file(snapshot: &str) -> String {
    snapshot.strip_suffix(".fits").map(|s| format!("{s}_mask.fits")).unwrap_or_else(|| format!("{snapshot}_mask.fits"))
}

/// `QDirIterator(root, Files, Subdirectories)` of the relink: the first file under `root` with
/// each of the `wanted` names (lowercase).
fn files_named(root: &Path, wanted: &std::collections::HashSet<String>, found: &mut std::collections::HashMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() {
            dirs.push(path);
        } else {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if wanted.contains(&name) && !found.contains_key(&name) {
                found.insert(name, path);
            }
        }
    }
    for d in dirs {
        if found.len() == wanted.len() {
            return;
        }
        files_named(&d, wanted, found);
    }
}

/// The project files under `root` (TStar walks Documents and the home folder): hidden folders
/// and the application data of the system are skipped.
fn project_files_under(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if name.starts_with('.') || name.eq_ignore_ascii_case("AppData") || name.eq_ignore_ascii_case("node_modules") {
                continue;
            }
            project_files_under(&path, out);
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("astrotproj")) {
            out.push(path);
        }
    }
}

impl AstroTApp {
    fn project_pref_value(&self, key: &str) -> String {
        self.session.engine.prefs.get(&format!("project.{key}")).cloned().unwrap_or_default()
    }

    fn set_project_pref_value(&mut self, key: &str, value: &str) {
        self.session.engine.prefs.insert(format!("project.{key}"), value.to_string());
    }

    fn clear_project_prefs(&mut self) {
        for key in ["active", "dirty", "untitled", "file", "name", "snapshotDir"] {
            self.session.engine.prefs.remove(&format!("project.{key}"));
        }
    }

    /// TStar `getProjectWorkingDirectory`: the folder of the open project, else the session folder.
    fn project_working_dir(&self) -> String {
        let file = self.project_pref_value("file");
        if let Some(dir) = Path::new(&file).parent().filter(|d| !file.is_empty() && d.is_dir()) {
            return dir.display().to_string();
        }
        self.session.engine.cwd.display().to_string()
    }

    // ------------------------------------------------------------------ entry points

    /// New, Open, Close and Delete of the Project menu.
    pub(crate) fn project_menu(&mut self, step: ProjectStep) {
        match step {
            ProjectStep::Delete(_) => self.project_delete_pick(),
            other => self.project_maybe_save(other),
        }
    }

    /// Save Workspace Project: to its file, or through Save As when it has none.
    pub(crate) fn project_save(&mut self) {
        let file = self.project_pref_value("file");
        if file.is_empty() {
            self.project_save_as();
        } else {
            self.project_save_to(Path::new(&file), None);
        }
    }

    /// Save Workspace Project As: the save dialog with the project filter.
    pub(crate) fn project_save_as(&mut self) {
        let dir = self.project_working_dir();
        let name = match self.project_pref_value("name") {
            n if n.is_empty() => String::new(),
            n => format!("{n}.astrotproj"),
        };
        self.browse(BrowserMode::ProjectSave, "Save Workspace Project As", dir, name);
    }

    /// The file chosen in the project dialogs.
    pub(crate) fn project_file_chosen(&mut self, mode: BrowserMode, path: String) {
        match mode {
            BrowserMode::ProjectOpen => {
                // `openWorkspaceProject`: the folder of the project becomes the working folder.
                if let Some(dir) = Path::new(&path).parent().filter(|d| d.is_dir()) {
                    self.session.engine.cwd = dir.to_path_buf();
                }
                self.project_close_all(ProjectStep::OpenFile(path), self.state.image_windows());
            }
            BrowserMode::ProjectSave => {
                let mut file = PathBuf::from(&path);
                if file.extension().is_none() {
                    file.set_extension("astrotproj");
                }
                if let Some(dir) = file.parent().filter(|d| d.is_dir()) {
                    self.session.engine.cwd = dir.to_path_buf();
                }
                let after = self.project_after_save.take();
                self.project_save_to(&file, after);
            }
            _ => {}
        }
    }

    /// The dialog of a project file was cancelled: a step waiting for the save is dropped.
    pub(crate) fn project_dialog_cancelled(&mut self) {
        self.project_after_save = None;
    }

    // ------------------------------------------------------------------ the questions

    /// TStar `maybeSaveWorkspaceProject`: an open project with changes asks first.
    fn project_maybe_save(&mut self, step: ProjectStep) {
        if self.project_pref_value("active") == "1" && self.project_pref_value("dirty") == "1" {
            let name = match self.project_pref_value("name") {
                n if n.is_empty() => self.tr("Untitled").to_string(),
                n => n,
            };
            self.message_box = Some(MessageBox {
                title: self.tr("Workspace project modified").to_string(),
                text: crate::l10n::t("The workspace project '%1' has unsaved changes (%2). Do you want to save it?")
                    .replace("%1", &name)
                    .replace("%2", crate::l10n::t(step.reason())),
                buttons: vec![Answer::Save, Answer::Discard, Answer::Cancel],
                topic: Topic::ProjectSave(step),
            });
            return;
        }
        self.project_continue(step);
    }

    /// The answer of "Workspace project modified".
    pub(crate) fn project_save_answered(&mut self, step: ProjectStep, answer: Answer) {
        match answer {
            Answer::Save => {
                let file = self.project_pref_value("file");
                if file.is_empty() {
                    // TStar asks where with "Save Workspace Project".
                    self.project_after_save = Some(step);
                    let dir = self.project_working_dir();
                    self.browse(BrowserMode::ProjectSave, "Save Workspace Project", dir, String::new());
                } else {
                    self.project_save_to(Path::new(&file), Some(step));
                }
            }
            Answer::Discard => self.project_continue(step),
            _ => {
                if step == ProjectStep::Exit {
                    self.installer_on_exit = None;
                }
            }
        }
    }

    /// What follows the save question.
    fn project_continue(&mut self, step: ProjectStep) {
        match step {
            ProjectStep::Open => {
                let dir = self.project_working_dir();
                self.browse(BrowserMode::ProjectOpen, "Open Workspace Project", dir, String::new());
            }
            ProjectStep::Exit => {
                let ids = self.state.image_windows();
                self.exit_after_project(ids);
            }
            other => {
                let ids = self.state.image_windows();
                self.project_close_all(other, ids);
            }
        }
    }

    /// TStar `closeAllWorkspaceWindows`: every image with unsaved changes asks
    /// (`CustomMdiSubWindow::canClose`), a "No" keeps the workspace as it is; then every window
    /// closes and the step goes on.
    pub(crate) fn project_close_all(&mut self, step: ProjectStep, mut left: Vec<u64>) {
        while let Some(id) = left.first().copied() {
            left.remove(0);
            let Some(WindowKind::Image { doc }) = self.state.window(id).map(|w| w.kind.clone()) else { continue };
            if !self.session.is_modified(doc) {
                continue;
            }
            let title = self.state.window(id).map(|w| w.title.clone()).unwrap_or_default();
            self.message_box = Some(MessageBox {
                title: self.tr("Unsaved Changes").to_string(),
                text: crate::l10n::t("The image '%1' has unsaved changes. Do you want to close it?").replace("%1", &title),
                buttons: vec![Answer::Yes, Answer::No],
                topic: Topic::ProjectCloseImages(step, left),
            });
            return;
        }
        let ids: Vec<u64> = self.state.windows.iter().map(|w| w.id).collect();
        for id in ids {
            self.close_window(id);
        }
        self.project_finish(step);
    }

    fn project_finish(&mut self, step: ProjectStep) {
        match step {
            ProjectStep::New => {
                self.clear_project_prefs();
                self.set_project_pref_value("active", "1");
                self.set_project_pref_value("dirty", "0");
                self.set_project_pref_value("untitled", "1");
                let name = self.tr("Untitled Workspace Project").to_string();
                self.set_project_pref_value("name", &name);
                self.project_baseline = None;
                self.session.log(LogLevel::Success, "New workspace project created.");
                self.show_console_temporarily(2.0);
            }
            ProjectStep::OpenFile(path) => self.project_load_from(Path::new(&path)),
            ProjectStep::Close => {
                self.clear_project_prefs();
                self.project_baseline = None;
                self.session.log(LogLevel::Info, "Workspace project closed.");
            }
            ProjectStep::Delete(name) => self.project_delete_confirm(name, true),
            ProjectStep::Open | ProjectStep::Exit => {}
        }
    }

    // ------------------------------------------------------------------ save

    /// TStar `saveWorkspaceProjectTo`: an empty workspace asks first.
    fn project_save_to(&mut self, file: &Path, after: Option<ProjectStep>) {
        if self.state.image_windows().is_empty() {
            self.message_box = Some(MessageBox {
                title: self.tr("Project is Empty").to_string(),
                text: self.tr("The workspace contains no images. Save an empty project anyway?").to_string(),
                buttons: vec![Answer::Yes, Answer::No],
                topic: Topic::ProjectSaveEmpty(file.display().to_string(), after),
            });
            return;
        }
        self.project_write(file, after);
    }

    /// The answer of "Project is Empty".
    pub(crate) fn project_save_empty_answered(&mut self, file: String, after: Option<ProjectStep>, answer: Answer) {
        if answer == Answer::Yes {
            self.project_write(Path::new(&file), after);
        }
    }

    /// The snapshots (current, undo, redo, masks) written on every core, then the descriptor.
    fn project_write(&mut self, file: &Path, after: Option<ProjectStep>) {
        let stem = stem_of(file);
        let base_dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
        if !base_dir.as_os_str().is_empty()
            && let Err(e) = std::fs::create_dir_all(&base_dir)
        {
            self.project_error(
                "Project Save Error",
                &format!("{}: {e}", crate::l10n::t("Cannot create project directory: %1").replace("%1", &base_dir.display().to_string())),
            );
            return;
        }
        let data_dir = self.session.engine.workspace_projects_dir().join(format!("{stem}_data"));
        if let Err(e) = std::fs::create_dir_all(&data_dir) {
            self.project_error(
                "Project Save Error",
                &format!("{}: {e}", crate::l10n::t("Cannot create projects directory: %1").replace("%1", &data_dir.display().to_string())),
            );
            return;
        }

        // `captureWorkspaceProjectState`: the image windows in the order they were created.
        let mut views = Vec::new();
        for (index, id) in self.state.image_windows().into_iter().enumerate() {
            let Some(w) = self.state.window(id) else { continue };
            let WindowKind::Image { doc } = w.kind else { continue };
            let Some(d) = self.session.doc(doc) else { continue };
            let base = format!("view_{index:04}_{}", sanitize(&w.title));
            let current = format!("{base}_current.fits");
            let mut files = vec![(current.clone(), d.image.clone(), d.mask.clone())];
            let mut undo = Vec::new();
            for (i, s) in d.undo.iter().enumerate() {
                let rel = format!("{base}_undo_{i:03}.fits");
                files.push((rel.clone(), s.image.clone(), s.mask.clone()));
                undo.push(rel);
            }
            let mut redo = Vec::new();
            for (i, s) in d.redo.iter().enumerate() {
                let rel = format!("{base}_redo_{i:03}.fits");
                files.push((rel.clone(), s.image.clone(), s.mask.clone()));
                redo.push(rel);
            }
            views.push(ViewSave {
                title: w.title.clone(),
                source: d.path.clone(),
                files,
                current,
                undo,
                undo_labels: d.undo.iter().map(|s| s.label.clone()).collect(),
                redo,
                redo_labels: d.redo.iter().map(|s| s.label.clone()).collect(),
                history: d.history.clone(),
                modified: self.session.is_modified(doc),
                rect: w.rect,
                shaded: w.shaded,
                maximized: w.maximized,
                display: serde_json::to_value(w.display).unwrap_or(Value::Null),
            });
        }

        // The snapshots of the earlier save that this one does not write any more go away.
        let written: std::collections::HashSet<String> =
            views.iter().flat_map(|v| v.files.iter().flat_map(|(f, _, _)| [f.clone(), mask_file(f)])).collect();
        if let Ok(entries) = std::fs::read_dir(&data_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("view_") && name.ends_with(".fits") && !written.contains(&name) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }

        // `QtConcurrent::map(saveJobs, saveProjectBufferSnapshot)`
        let jobs: Vec<(&str, &astrot_core::Image, Option<&Vec<f32>>, &str)> = views
            .iter()
            .flat_map(|v| v.files.iter().map(move |(f, img, mask)| (f.as_str(), img, mask.as_ref(), v.title.as_str())))
            .collect();
        let failures: Vec<String> = crate::parx::map_collect(&jobs[..], |(f, img, mask, title)| {
            let path = data_dir.join(f);
            let mut result = write_snapshot(&path, img);
            if result.is_ok()
                && let Some(m) = mask
            {
                let mut layer = astrot_core::Image::from_planar(img.width(), img.height(), 1, (*m).clone());
                if let Ok(l) = layer.as_mut() {
                    l.meta.display_top_down = img.meta.display_top_down;
                }
                result = layer.and_then(|l| write_snapshot(&data_dir.join(mask_file(f)), &l));
            }
            result
                .err()
                .map(|e| crate::l10n::t("Failed to save project snapshot for '%1': %2").replace("%1", title).replace("%2", &e.to_string()))
        })
        .into_iter()
        .flatten()
        .collect();
        for line in failures {
            self.session.log(LogLevel::Error, line);
        }

        let images: Vec<Value> = views
            .iter()
            .map(|v| {
                let abs = v.source.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                let rel = v.source.as_ref().map(|p| relative_to(p, &base_dir)).unwrap_or_default();
                let name = v.source.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                json!({
                    "title": v.title,
                    "sourcePath": abs,
                    "sourcePathAbs": abs,
                    "sourcePathRel": rel,
                    "sourceFileName": name,
                    "currentSnapshot": v.current,
                    "undoSnapshots": v.undo,
                    "undoLabels": v.undo_labels,
                    "redoSnapshots": v.redo,
                    "redoLabels": v.redo_labels,
                    "history": v.history,
                    "modified": v.modified,
                    "geometry": {"x": v.rect[0], "y": v.rect[1], "w": v.rect[2], "h": v.rect[3]},
                    "shaded": v.shaded,
                    "maximized": v.maximized,
                    "display": v.display,
                })
            })
            .collect();
        // The checkpoints of the engine (`checkpoint_save`) belong to the project file.
        let checkpoints = std::fs::read_to_string(file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|d| d.get("checkpoints").cloned())
            .unwrap_or_else(|| json!([]));
        let root = json!({
            "version": 1,
            "app": "AstroT",
            "name": stem,
            "savedUtc": astrot_core::time::iso_utc_now(),
            "snapshotDir": data_dir.display().to_string(),
            "images": images,
            "checkpoints": checkpoints,
        });
        // `QSaveFile`: written beside, then put in place.
        let text = format!("{}\n", serde_json::to_string_pretty(&root).unwrap_or_default());
        let tmp = file.with_extension("astrotproj.tmp");
        if let Err(e) = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, file)) {
            let _ = std::fs::remove_file(&tmp);
            self.project_error(
                "Project Save Error",
                &format!("{}: {e}", crate::l10n::t("Cannot open project file for writing: %1").replace("%1", &file.display().to_string())),
            );
            return;
        }

        self.set_project_pref_value("active", "1");
        self.set_project_pref_value("untitled", "0");
        self.set_project_pref_value("dirty", "0");
        self.set_project_pref_value("file", &file.display().to_string());
        self.set_project_pref_value("name", &stem);
        self.set_project_pref_value("snapshotDir", &data_dir.display().to_string());
        self.project_baseline = None;
        // `setModified(false)` on every viewer.
        for d in &mut self.session.docs {
            d.clean_revision = d.revision;
        }
        self.session.log(LogLevel::Success, crate::l10n::t("Workspace project saved: %1").replace("%1", &file.display().to_string()));
        self.show_console_temporarily(2.0);
        if let Some(step) = after {
            self.project_continue(step);
        }
    }

    fn project_error(&mut self, title: &str, text: &str) {
        self.session.log(LogLevel::Error, text.to_string());
        self.message_box =
            Some(MessageBox { title: self.tr(title).to_string(), text: text.to_string(), buttons: vec![Answer::Ok], topic: Topic::Notice });
    }

    // ------------------------------------------------------------------ open

    /// TStar `loadWorkspaceProjectFrom`: the project as it is, or first the question of
    /// `resolveSourcePath` when a source image of a view cannot be found.
    fn project_load_from(&mut self, file: &Path) {
        self.project_load(file, None, true);
    }

    /// The answer of "Missing source images": a folder to search, or the project as it is.
    pub(crate) fn project_relink_answered(&mut self, file: String, answer: Answer) {
        if answer == Answer::Yes {
            self.project_relink = Some(file.clone());
            let dir = Path::new(&file).parent().map(|d| d.display().to_string()).unwrap_or_default();
            self.browse(BrowserMode::ProjectRelink, "Select relink root folder", dir, String::new());
        } else {
            self.project_load(Path::new(&file), None, false);
        }
    }

    /// The folder chosen for the relink (`None` when the dialog was closed).
    pub(crate) fn project_relink_chosen(&mut self, root: Option<String>) {
        if let Some(file) = self.project_relink.take() {
            self.project_load(Path::new(&file), root.filter(|r| !r.is_empty()).map(PathBuf::from), false);
        }
    }

    /// TStar `restoreWorkspaceProjectState`; `relink` is the folder searched for the source images
    /// that moved, `ask` whether the question may still be asked.
    fn project_load(&mut self, file: &Path, relink: Option<PathBuf>, ask: bool) {
        let doc: Value = match std::fs::read_to_string(file) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    self.project_error("Project Load Error", &crate::l10n::t("Invalid project file: %1").replace("%1", &e.to_string()));
                    return;
                }
            },
            Err(_) => {
                self.project_error(
                    "Project Load Error",
                    &crate::l10n::t("Cannot open project file: %1").replace("%1", &file.display().to_string()),
                );
                return;
            }
        };
        let stem = stem_of(file);
        let base_dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
        // The snapshots: the folder in the file, else the project root, else beside the file.
        let mut data_dir = PathBuf::from(doc.get("snapshotDir").and_then(Value::as_str).unwrap_or_default());
        if data_dir.as_os_str().is_empty() {
            data_dir = self.session.engine.workspace_projects_dir().join(format!("{stem}_data"));
        }
        if !data_dir.is_dir() {
            data_dir = base_dir.join(format!("{stem}_data"));
        }

        let views: Vec<Value> = doc.get("images").and_then(Value::as_array).cloned().unwrap_or_default();
        // `resolveSourcePath`: absolute, relative to the project, the legacy key (also relative),
        // then the file of that name under the relink folder.
        let source_name = |v: &Value| -> String {
            let get = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
            let name = get("sourceFileName");
            if !name.is_empty() {
                return name;
            }
            let file_name = |p: String| Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match get("sourcePath") {
                legacy if !legacy.is_empty() => file_name(legacy),
                _ => file_name(get("sourcePathAbs")),
            }
        };
        let direct = |v: &Value| -> Option<PathBuf> {
            let get = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
            let rel = get("sourcePathRel");
            let legacy = get("sourcePath");
            let candidates = [
                get("sourcePathAbs"),
                if rel.is_empty() { String::new() } else { base_dir.join(&rel).display().to_string() },
                legacy.clone(),
                if legacy.is_empty() { String::new() } else { base_dir.join(&legacy).display().to_string() },
            ];
            candidates.into_iter().filter(|c| !c.is_empty()).map(PathBuf::from).find(|p| p.is_file())
        };
        // "Missing source images": asked once, when a view names a source that is not found
        if ask && views.iter().any(|v| direct(v).is_none() && !source_name(v).is_empty()) {
            self.message_box = Some(MessageBox {
                title: self.tr("Missing source images").to_string(),
                text: self.tr("Some source images are missing. Do you want to select a folder for automatic relink?").to_string(),
                buttons: vec![Answer::Yes, Answer::No],
                topic: Topic::ProjectRelink(file.display().to_string()),
            });
            return;
        }
        // the relink folder is walked once; the first file of each name wins (case ignored)
        let mut relinked: std::collections::HashMap<String, PathBuf> = std::collections::HashMap::new();
        if let Some(root) = &relink {
            let wanted: std::collections::HashSet<String> =
                views.iter().filter(|v| direct(v).is_none()).map(|v| source_name(v).to_lowercase()).filter(|n| !n.is_empty()).collect();
            if !wanted.is_empty() {
                files_named(root, &wanted, &mut relinked);
            }
        }
        // Every snapshot is read on every core (`QtConcurrent::map(loadJobs, ...)`).
        let strings = |v: &Value, key: &str| -> Vec<String> {
            v.get(key)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
                .unwrap_or_default()
        };
        let mut wanted: Vec<String> = Vec::new();
        for v in &views {
            if let Some(c) = v.get("currentSnapshot").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                wanted.push(c.to_string());
            }
            wanted.extend(strings(v, "undoSnapshots"));
            wanted.extend(strings(v, "redoSnapshots"));
        }
        let loaded: std::collections::HashMap<String, (astrot_core::Image, Option<Vec<f32>>)> =
            crate::parx::map_collect(&wanted[..], |rel| {
                let path = data_dir.join(rel);
                let img = astrot_io::load_snapshot(&path).ok()?;
                let mask_path = data_dir.join(mask_file(rel));
                let mask = mask_path.is_file().then(|| astrot_io::load_snapshot(&mask_path).ok()).flatten().map(|m| m.data().to_vec());
                Some((rel.clone(), (img, mask)))
            })
            .into_iter()
            .flatten()
            .collect();

        let resolve = |v: &Value| -> Option<PathBuf> {
            direct(v).or_else(|| relinked.get(&source_name(v).to_lowercase()).cloned()).filter(|p| p.is_file())
        };

        let mut restored = 0usize;
        for v in &views {
            let title = v.get("title").and_then(Value::as_str).unwrap_or("Untitled").to_string();
            let current = v.get("currentSnapshot").and_then(Value::as_str).unwrap_or_default().to_string();
            if current.is_empty() {
                continue;
            }
            let source = resolve(v);
            let (image, mask) = match loaded.get(&current) {
                Some((img, mask)) => (img.clone(), mask.clone()),
                // The snapshot is missing: the source image, as it was opened.
                None => match source.as_ref().map(astrot_io::load_plan) {
                    Some(Ok(img)) => (img, None),
                    _ => {
                        self.session.log(
                            LogLevel::Error,
                            crate::l10n::t("Cannot restore '%1': snapshot and source image are missing.").replace("%1", &title),
                        );
                        continue;
                    }
                },
            };
            let id = self.session.add_image(title.clone(), image, source);
            let snapshots = |files: Vec<String>, labels: Vec<String>| -> Vec<Snapshot> {
                files
                    .iter()
                    .enumerate()
                    .filter_map(|(i, f)| {
                        loaded.get(f).map(|(img, mask)| Snapshot {
                            label: labels.get(i).cloned().unwrap_or_default(),
                            image: img.clone(),
                            mask: mask.clone(),
                        })
                    })
                    .collect()
            };
            let undo = snapshots(strings(v, "undoSnapshots"), strings(v, "undoLabels"));
            let redo = snapshots(strings(v, "redoSnapshots"), strings(v, "redoLabels"));
            let history = strings(v, "history");
            let modified = v.get("modified").and_then(Value::as_bool).unwrap_or(false);
            if let Some(d) = self.session.docs.iter_mut().find(|d| d.id == id) {
                d.mask = mask;
                d.undo = undo;
                d.redo = redo;
                d.history = history;
                // `setModified`: a view saved with changes still has them.
                d.clean_revision = if modified { 0 } else { d.revision };
            }
            let win = self.show_doc(id);
            let geometry = v.get("geometry");
            let num = |k: &str| geometry.and_then(|g| g.get(k)).and_then(Value::as_f64).map(|x| x as f32);
            let display = v.get("display").cloned().and_then(|d| serde_json::from_value(d).ok());
            if let Some(w) = self.state.window_mut(win) {
                if let (Some(x), Some(y), Some(wd), Some(ht)) = (num("x"), num("y"), num("w"), num("h"))
                    && wd > 0.0
                    && ht > 0.0
                {
                    w.rect = [x, y, wd, ht];
                }
                w.maximized = v.get("maximized").and_then(Value::as_bool).unwrap_or(false);
                w.shaded = v.get("shaded").and_then(Value::as_bool).unwrap_or(false);
                if display.is_some() {
                    w.display = display;
                }
            }
            self.user_sized.insert(win);
            restored += 1;
        }
        let _ = restored;

        self.set_project_pref_value("active", "1");
        self.set_project_pref_value("dirty", "0");
        self.set_project_pref_value("untitled", "0");
        self.set_project_pref_value("file", &file.display().to_string());
        self.set_project_pref_value("name", &stem);
        self.set_project_pref_value("snapshotDir", &data_dir.display().to_string());
        self.project_baseline = None;
        self.show_console_temporarily(2.0);
        self.session.log(LogLevel::Success, crate::l10n::t("Workspace project loaded: %1").replace("%1", &file.display().to_string()));
    }

    // ------------------------------------------------------------------ delete

    /// The `_data` folders of the project root, by name.
    fn project_names(&self) -> Vec<(String, PathBuf)> {
        let root = self.session.engine.workspace_projects_dir();
        let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(&root)
            .map(|it| {
                it.flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        name.strip_suffix("_data").map(|n| (n.to_string(), e.path()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// `QInputDialog::getItem` "Select a project to delete:".
    fn project_delete_pick(&mut self) {
        let names: Vec<String> = self.project_names().into_iter().map(|(n, _)| n).collect();
        if names.is_empty() {
            self.message_box = Some(MessageBox {
                title: self.tr("No Projects").to_string(),
                text: self.tr("No workspace projects found.").to_string(),
                buttons: vec![Answer::Ok],
                topic: Topic::Notice,
            });
            return;
        }
        self.project_pick = 0;
        self.message_box = Some(MessageBox {
            title: self.tr("Delete Workspace Project").to_string(),
            text: self.tr("Select a project to delete:").to_string(),
            buttons: vec![Answer::Ok, Answer::Cancel],
            topic: Topic::ProjectDeletePick(names),
        });
    }

    /// The project picked: the open one is saved and closed first.
    pub(crate) fn project_delete_picked(&mut self, name: String) {
        let file = self.project_pref_value("file");
        let active = self.project_pref_value("active") == "1"
            && (self.project_pref_value("name") == name || (!file.is_empty() && stem_of(Path::new(&file)) == name));
        if active {
            self.project_maybe_save(ProjectStep::Delete(name));
        } else {
            self.project_delete_confirm(name, false);
        }
    }

    /// "Confirm Deletion".
    fn project_delete_confirm(&mut self, name: String, was_active: bool) {
        let file = if was_active { self.project_pref_value("file") } else { String::new() };
        if was_active {
            self.clear_project_prefs();
            self.project_baseline = None;
        }
        self.message_box = Some(MessageBox {
            title: self.tr("Confirm Deletion").to_string(),
            text: crate::l10n::t("Delete project '%1' and all its snapshots? This action cannot be undone.").replace("%1", &name),
            buttons: vec![Answer::Yes, Answer::No],
            topic: Topic::ProjectDelete(name, file),
        });
    }

    /// The data folder goes; the project files that point to it are offered for deletion.
    pub(crate) fn project_delete_confirmed(&mut self, name: String, open_file: String) {
        let Some((_, data_dir)) = self.project_names().into_iter().find(|(n, _)| *n == name) else { return };
        if let Err(e) = std::fs::remove_dir_all(&data_dir) {
            self.project_error(
                "Deletion Error",
                &format!(
                    "{} ({e})",
                    crate::l10n::t("Failed to delete project snapshots directory: %1").replace("%1", &data_dir.display().to_string())
                ),
            );
            return;
        }
        let mut candidates: Vec<PathBuf> = Vec::new();
        if !open_file.is_empty() && Path::new(&open_file).is_file() {
            candidates.push(PathBuf::from(&open_file));
        }
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(home) = astrot_core::dirs::home() {
            roots.push(home.join("Documents"));
            roots.push(home);
        }
        let mut found = Vec::new();
        for root in &roots {
            project_files_under(root, &mut found);
        }
        found.sort();
        found.dedup();
        for f in found {
            if candidates.contains(&f) {
                continue;
            }
            let points_here = std::fs::read_to_string(&f)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|d| d.get("snapshotDir").and_then(Value::as_str).map(PathBuf::from))
                .is_some_and(|snap| snap == data_dir);
            if points_here {
                candidates.push(f);
            }
        }
        self.session.log(LogLevel::Info, crate::l10n::t("Deleted workspace project '%1' and its snapshots.").replace("%1", &name));
        if candidates.is_empty() {
            self.project_deleted_notice(&name, &[]);
            return;
        }
        let list = candidates.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
        self.message_box = Some(MessageBox {
            title: self.tr("Delete Workspace Project").to_string(),
            text: crate::l10n::t("The following project files referencing this workspace were found: %1 Delete these files?")
                .replace("%1", &format!("\n{list}\n")),
            buttons: vec![Answer::Yes, Answer::No],
            topic: Topic::ProjectDeleteFiles(name, candidates.iter().map(|p| p.display().to_string()).collect()),
        });
    }

    /// The answer about the project files.
    pub(crate) fn project_delete_files_answered(&mut self, name: String, files: Vec<String>, answer: Answer) {
        let mut deleted = Vec::new();
        if answer == Answer::Yes {
            for f in files {
                if std::fs::remove_file(&f).is_ok() {
                    deleted.push(f);
                }
            }
        }
        self.project_deleted_notice(&name, &deleted);
    }

    /// "Project Deleted".
    fn project_deleted_notice(&mut self, name: &str, deleted: &[String]) {
        let mut text = crate::l10n::t("Workspace project '%1' has been deleted.").replace("%1", name);
        text.push('\n');
        if deleted.is_empty() {
            text.push_str(crate::l10n::t("Note: The .astrotproj file itself (if it exists) was NOT deleted and must be manually removed."));
        } else {
            text.push_str(&crate::l10n::t("Deleted project files: %1").replace("%1", &deleted.join(", ")));
        }
        self.message_box =
            Some(MessageBox { title: self.tr("Project Deleted").to_string(), text, buttons: vec![Answer::Ok], topic: Topic::Notice });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_tstar() {
        assert_eq!(sanitize("orion sip.fit"), "orion_sip_fit");
        assert_eq!(sanitize("a  b"), "a_b");
        assert_eq!(sanitize(""), "item");
        assert_eq!(mask_file("view_0000_x_current.fits"), "view_0000_x_current_mask.fits");
        assert_eq!(stem_of(Path::new("C:/p/m42.astrotproj")), "m42");
    }

    #[test]
    fn a_moved_source_image_is_found_in_the_relink_folder() {
        let dir = std::env::temp_dir().join(format!("astrot_relink_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("old")).unwrap();
        std::fs::create_dir_all(dir.join("new").join("deep")).unwrap();
        let mut app = AstroTApp::new();
        app.session.engine.prefs.insert("paths/project_root".into(), dir.join("root").display().to_string());
        let img = astrot_core::Image::from_planar(6, 4, 1, (0..24).map(|i| i as f32 / 24.0).collect()).unwrap();
        let src = dir.join("old").join("M42.fit");
        write_snapshot(&src, &img).unwrap();
        let d = app.session.add_image("M42", img.clone(), Some(src.clone()));
        app.show_doc(d);
        let file = dir.join("p.astrotproj");
        app.project_write(&file, None);
        // the source moves and the snapshot is lost: only the relink can restore the view
        let moved = dir.join("new").join("deep").join("m42.FIT");
        std::fs::rename(&src, &moved).unwrap();
        std::fs::remove_file(dir.join("root/p_data/view_0000_M42_current.fits")).unwrap();
        app.project_close_all(ProjectStep::OpenFile(file.display().to_string()), app.state.image_windows());
        assert!(app.session.docs.is_empty());
        assert!(matches!(app.message_box.as_ref().map(|m| &m.topic), Some(Topic::ProjectRelink(_))));
        app.message_box = None;
        app.project_relink = Some(file.display().to_string());
        app.project_relink_chosen(Some(dir.join("new").display().to_string()));
        assert_eq!(app.session.docs.len(), 1);
        assert_eq!(app.session.docs[0].path.as_deref(), Some(moved.as_path()));
        assert_eq!(app.session.docs[0].image.data(), img.data());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_project_saves_and_restores_every_window_with_its_history() {
        let dir = std::env::temp_dir().join(format!("astrot_ws_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = AstroTApp::new();
        app.session.engine.prefs.insert("paths/project_root".into(), dir.join("root").display().to_string());
        let a = astrot_core::Image::from_planar(8, 6, 1, (0..48).map(|i| i as f32 / 10.0).collect()).unwrap();
        let b = astrot_core::Image::from_planar(4, 4, 3, vec![0.25; 48]).unwrap();
        let da = app.session.add_image("first", a.clone(), None);
        app.show_doc(da);
        let db = app.session.add_image("second", b, None);
        app.show_doc(db);
        // a history on the first image
        let mut changed = a.clone();
        changed.map_inplace(|v| v * 0.5);
        if let Some(d) = app.session.docs.iter_mut().find(|d| d.id == da) {
            d.undo.push(Snapshot { label: "half".into(), image: d.image.clone(), mask: Some(vec![1.0; 48]) });
            d.history.push("half".into());
            d.image = changed.clone();
            d.revision += 1;
        }
        let file = dir.join("proj.astrotproj");
        app.project_write(&file, None);
        assert!(file.is_file());
        assert!(dir.join("root/proj_data/view_0000_first_undo_000_mask.fits").is_file());
        assert!(!app.session.is_modified(da));

        // close everything and open the project again
        app.project_close_all(ProjectStep::OpenFile(file.display().to_string()), app.state.image_windows());
        assert_eq!(app.session.docs.len(), 2);
        let first = app.session.docs.iter().find(|d| d.title == "first").unwrap();
        assert_eq!(first.image.data(), changed.data());
        assert_eq!(first.undo.len(), 1);
        assert_eq!(first.undo[0].label, "half");
        assert_eq!(first.undo[0].image.data(), a.data());
        assert_eq!(first.undo[0].mask.as_deref(), Some(&[1.0f32; 48][..]));
        assert_eq!(first.history, vec!["half".to_string()]);
        assert_eq!(app.session.engine.prefs.get("project.name").map(String::as_str), Some("proj"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
