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

//! The workspace projects of the Project menu (`MainWindow.cpp`, "Workspace Project"):
//! every image window with its undo and redo history saved as snapshots in
//! `<project root>/<name>_data`, the descriptor in a `.astrotproj` file, and the whole workspace
//! restored from it. New, Open, Save, Save As, Close and Delete ask the same questions as the reference
//! (save the changes of the open project, close the images with unsaved changes, confirm the
//! deletion). The state of the open project lives in the `project.*` preferences of the engine,
//! which `checkpoint_save` reads.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::app::AstroTApp;
use crate::msgbox::{Answer, MessageBox, Topic};
use crate::projectjob::{Loading, ProjectJob, Saving, Task, Work, data_dir_for, own, owner_of};
use crate::session::{LogLevel, Snapshot};
use crate::state::{BrowserMode, WindowKind};
use crate::states::{Look, Saved, State};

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
    /// The reason the reference gives in "Workspace project modified".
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

/// `sanitizeProjectComponent`.
fn sanitize(input: &str) -> String {
    let mut out: String = input.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim().to_string();
    // the paths of Windows have a limit
    let out: String = out.chars().take(60).collect();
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

/// A snapshot of a buffer: a float FITS with the rows in the order of the memory (`.tsnap`); the
/// project file tells which one is on top.
pub(crate) fn write_snapshot(path: &Path, image: &astrot_core::Image) -> astrot_core::Result<()> {
    astrot_io::save(
        path,
        image,
        &astrot_io::SaveOptions { format: Some(astrot_io::FileFormat::Fits), sample: astrot_core::SampleFormat::F32, ..Default::default() },
    )
}

/// The mask of a snapshot, beside it as a mono float FITS.
pub(crate) fn mask_file(snapshot: &str) -> String {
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

/// The project files under `root` (the reference walks Documents and the home folder): hidden folders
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

/// The text of a project file, when it is one.
fn read_project(file: &Path) -> Result<Value, String> {
    let named = |text: &str| crate::l10n::t_dyn(text).replace("%1", &file.display().to_string());
    let text = std::fs::read_to_string(file).map_err(|_| named("Cannot open project file: %1"))?;
    let bad = |why: &str| crate::l10n::t("Invalid project file: %1").replace("%1", why);
    let doc: Value = serde_json::from_str(&text).map_err(|e| bad(&e.to_string()))?;
    if doc.get("images").is_some_and(Value::is_array) || doc.get("checkpoints").is_some() {
        Ok(doc)
    } else {
        Err(bad(&file.display().to_string()))
    }
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn look_json(l: &Look) -> Value {
    json!({ "size": l.size, "topDown": l.top_down, "format": l.format, "masked": l.masked })
}

fn look_of(files: &Value, name: &str) -> Option<Look> {
    let v = files.get(name)?;
    Some(Look {
        size: serde_json::from_value(v.get("size")?.clone()).ok()?,
        top_down: v.get("topDown")?.as_bool()?,
        format: serde_json::from_value(v.get("format")?.clone()).ok()?,
        masked: v.get("masked")?.as_bool()?,
    })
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

    /// `getProjectWorkingDirectory`: the folder of the open project, else the session folder.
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
                // A file that is no project leaves the open images where they are.
                if let Err(why) = read_project(Path::new(&path)) {
                    self.project_asked = false;
                    self.project_error("Project Load Error", &why);
                    return;
                }
                if !std::mem::take(&mut self.project_asked) {
                    // `openWorkspaceProject` from the recent projects, a drop or the system
                    self.project_maybe_save(ProjectStep::OpenFile(path));
                    return;
                }
                // `openWorkspaceProject`: the folder of the project becomes the working folder.
                if let Some(dir) = Path::new(&path).parent().filter(|d| d.is_dir()) {
                    self.session.engine.cwd = astrot_core::paths::native(dir);
                }
                self.project_close_all(ProjectStep::OpenFile(path), self.state.image_windows());
            }
            BrowserMode::ProjectSave => {
                let mut file = PathBuf::from(&path);
                if file.extension().is_none() {
                    file.set_extension("astrotproj");
                }
                if let Some(dir) = file.parent().filter(|d| d.is_dir()) {
                    self.session.engine.cwd = astrot_core::paths::native(dir);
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
        self.project_asked = false;
    }

    /// The images stay as they are while a project is saved or opened.
    pub(crate) fn no_project_job(&self) -> Result<(), String> {
        if self.project_job.is_some() {
            return Err(crate::l10n::t("Wait for the end of the operation in progress.").to_string());
        }
        Ok(())
    }

    // ------------------------------------------------------------------ the questions

    /// `maybeSaveWorkspaceProject`: an open project with changes asks first.
    fn project_maybe_save(&mut self, step: ProjectStep) {
        // a project being saved or opened ends first
        self.end_project_job();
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
                    // The reference asks where with "Save Workspace Project".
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
            ProjectStep::OpenFile(path) => {
                self.project_asked = true;
                self.project_file_chosen(BrowserMode::ProjectOpen, path);
            }
            ProjectStep::Open => {
                self.project_asked = true;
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

    /// `closeAllWorkspaceWindows`: every image with unsaved changes asks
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

    /// `saveWorkspaceProjectTo`: an empty workspace asks first.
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

    /// The images, their histories and masks go to new files on the worker threads, then
    /// [`Self::project_saved`] writes the project file.
    pub(crate) fn project_write(&mut self, file: &Path, after: Option<ProjectStep>) {
        // the steps being made again are in no list of the image yet, and a tool changes its image
        if self.replay.is_some() || self.engine_busy() {
            self.installer_on_exit = None;
            self.project_error("Project Save Error", crate::l10n::t("Wait for the end of the operation in progress."));
            return;
        }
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
        let data_dir = data_dir_for(&self.session.engine.workspace_projects_dir(), file, &stem);
        if let Err(e) = std::fs::create_dir_all(&data_dir) {
            self.project_error(
                "Project Save Error",
                &format!("{}: {e}", crate::l10n::t("Cannot create projects directory: %1").replace("%1", &data_dir.display().to_string())),
            );
            return;
        }

        // The files of the last save stay until the new ones are complete.
        let taken = |name: &str| data_dir.join(name).exists();
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        let fresh = |name: String| if taken(&name) { name.replace(".fits", &format!("_{stamp:x}.fits")) } else { name };
        let mut tasks: Vec<(Task, u64)> = Vec::new();
        let (mut keep, mut written) = (HashSet::new(), Vec::new());
        let (mut docs, mut states) = (Vec::new(), Vec::new());
        let mut files = serde_json::Map::new();
        let mut images = Vec::new();
        // `captureWorkspaceProjectState`: the image windows in the order they were created.
        for (index, id) in self.state.image_windows().into_iter().enumerate() {
            let Some(w) = self.state.window(id) else { continue };
            let WindowKind::Image { doc } = w.kind else { continue };
            let Some(d) = self.session.doc(doc) else { continue };
            let base = format!("view_{index:04}_{}", sanitize(&w.title));
            let mut note = |name: &str, look: &Look| {
                keep.insert(name.to_string());
                if look.masked {
                    keep.insert(mask_file(name));
                }
                files.insert(name.to_string(), look_json(look));
            };
            let look = Look::of(&d.image, d.mask.is_some());
            let old = d.saved.as_ref().filter(|(r, _)| *r == d.revision).and_then(|(_, s)| s.name_in(&data_dir));
            let current = old.unwrap_or_else(|| {
                let name = fresh(format!("{base}_current.fits"));
                written.push(name.clone());
                tasks.push((Task::Now { doc, revision: d.revision, name: name.clone(), title: w.title.clone() }, look.bytes()));
                name
            });
            note(&current, &look);
            docs.push((doc, d.revision, current.clone()));
            let mut list = |steps: &[Snapshot], what: &str| -> Vec<String> {
                let one = |(i, s): (usize, &Snapshot)| {
                    let look = s.state.look();
                    let name = s.state.saved().and_then(|f| f.name_in(&data_dir)).unwrap_or_else(|| {
                        let name = fresh(format!("{base}_{what}_{i:03}.fits"));
                        written.push(name.clone());
                        tasks.push((Task::Then { state: s.state.clone(), name: name.clone(), title: w.title.clone() }, look.bytes()));
                        states.push((s.state.clone(), name.clone()));
                        name
                    });
                    note(&name, &look);
                    name
                };
                steps.iter().enumerate().map(one).collect()
            };
            let (undo, redo) = (list(&d.undo, "undo"), list(&d.redo, "redo"));
            let labels = |l: &[Snapshot]| l.iter().map(|s| s.label.clone()).collect::<Vec<_>>();
            let kinds = |l: &[Snapshot]| l.iter().map(|s| kind_name(s.kind)).collect::<Vec<_>>();
            let abs = d.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            images.push(json!({
                "title": w.title,
                "sourcePath": abs,
                "sourcePathAbs": abs,
                "sourcePathRel": d.path.as_ref().map(|p| relative_to(p, &base_dir)).unwrap_or_default(),
                "sourceFileName": d.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "currentSnapshot": current,
                "undoSnapshots": undo,
                "undoLabels": labels(&d.undo),
                "undoKinds": kinds(&d.undo),
                "redoKinds": kinds(&d.redo),
                "redoSnapshots": redo,
                "redoLabels": labels(&d.redo),
                "redoEntries": d.redo.iter().map(|s| s.entry.clone().unwrap_or_default()).collect::<Vec<_>>(),
                "history": d.history,
                "stepsBefore": d.dropped,
                "modified": self.session.is_modified(doc),
                "geometry": {"x": w.rect[0], "y": w.rect[1], "w": w.rect[2], "h": w.rect[3]},
                "shaded": w.shaded,
                "maximized": w.maximized,
                "display": serde_json::to_value(w.display).unwrap_or(Value::Null),
            }));
        }
        // The checkpoints of the engine (`checkpoint_save`) follow the open project to its new file.
        let open = self.project_pref_value("file");
        let from = if open.is_empty() { file.to_path_buf() } else { PathBuf::from(&open) };
        let from_dir = PathBuf::from(self.project_pref_value("snapshotDir"));
        let checkpoints = read_project(&from).ok().and_then(|d| d.get("checkpoints").cloned()).unwrap_or_else(|| json!([]));
        if from_dir.is_dir() && from_dir != data_dir {
            for name in checkpoints.as_array().into_iter().flatten().filter_map(|c| c.get("file").and_then(Value::as_str)) {
                let path = from_dir.join(name);
                if path.is_file() && !taken(name) {
                    written.push(name.to_string());
                    tasks.push((Task::Copy { from: path, name: name.to_string() }, 0));
                }
            }
        }
        // Room for the new files beside the old ones.
        let needed: u64 = tasks.iter().map(|(_, bytes)| bytes).sum();
        if let Some(free) = astrot_core::host::free_disk_bytes(&data_dir).filter(|free| *free < needed + (1 << 30)) {
            let text = crate::l10n::t("There is not enough space on the disk to save the project: %1 GB are needed and %2 GB are free.")
                .replace("%1", &crate::space::gigabytes(needed))
                .replace("%2", &crate::space::gigabytes(free));
            self.installer_on_exit = None;
            self.project_error("Project Save Error", &text);
            return;
        }
        let root = json!({
            "version": 1,
            "app": "AstroT",
            "name": stem,
            "savedUtc": astrot_core::time::iso_utc_now(),
            "snapshotDir": data_dir.display().to_string(),
            "images": images,
            "files": files,
            "checkpoints": checkpoints,
        });
        let layout = self.project_layout();
        let work = Saving { file: file.to_path_buf(), after, stem, root, keep, written, docs, states, layout };
        self.show_console_temporarily(4.0);
        self.start_project_job(ProjectJob::new(Work::Save(Box::new(work)), data_dir, tasks));
    }

    /// The files are written: the project file takes them, and the ones of the last save go. After
    /// a failure the project stays as it was.
    pub(crate) fn project_saved(&mut self, s: Saving, data_dir: &Path, mut errors: Vec<String>, stopped: bool) {
        let Saving { file, after, stem, root, keep, written, docs, states, layout } = s;
        if errors.is_empty() && !stopped {
            // `QSaveFile`: written beside, then put in place.
            let text = format!("{}\n", serde_json::to_string_pretty(&root).unwrap_or_default());
            let tmp = file.with_extension("astrotproj.tmp");
            let put = || -> std::io::Result<()> {
                use std::io::Write;
                own(data_dir, &file)?;
                let mut out = std::fs::File::create(&tmp)?;
                out.write_all(text.as_bytes())?;
                out.sync_all()?;
                drop(out);
                std::fs::rename(&tmp, &file)
            };
            if let Err(e) = put() {
                let _ = std::fs::remove_file(&tmp);
                let text = crate::l10n::t("Cannot open project file for writing: %1").replace("%1", &file.display().to_string());
                errors.push(format!("{text}: {e}"));
            }
        }
        if !errors.is_empty() || stopped {
            for name in &written {
                let _ = std::fs::remove_file(data_dir.join(name));
                let _ = std::fs::remove_file(data_dir.join(mask_file(name)));
            }
            // a folder made for this save alone
            let _ = std::fs::remove_dir(data_dir);
            self.installer_on_exit = None;
            if stopped {
                self.session.log(LogLevel::Warning, crate::l10n::t("The project was not saved: the operation was stopped."));
                return;
            }
            let first = errors[0].clone();
            errors.iter().skip(1).for_each(|e| self.session.log(LogLevel::Error, e.clone()));
            self.project_error(
                "Project Save Error",
                &format!("{first}\n{}", crate::l10n::t("The project was not saved, and its last version is as it was.")),
            );
            return;
        }
        for entry in std::fs::read_dir(data_dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("view_") && name.ends_with(".fits") && !keep.contains(&name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        for (state, name) in states {
            state.set_saved(Saved::new(data_dir.join(name)));
        }
        self.set_project_pref_value("active", "1");
        self.set_project_pref_value("untitled", "0");
        self.set_project_pref_value("dirty", "0");
        self.set_project_pref_value("file", &file.display().to_string());
        self.set_project_pref_value("name", &stem);
        self.set_project_pref_value("snapshotDir", &data_dir.display().to_string());
        self.recent.add_project(&file);
        // what has changed since the start of the save is not in it
        self.project_baseline = Some((layout, false));
        // `setModified(false)` on every viewer.
        for (doc, revision, name) in docs {
            if let Ok(d) = self.session.doc_mut(doc) {
                d.clean_revision = revision;
                d.saved = Saved::new(data_dir.join(name)).map(|s| (revision, s));
            }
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

    /// `loadWorkspaceProjectFrom`: the project as it is, or first the question of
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

    /// `restoreWorkspaceProjectState`; `relink` is the folder searched for the source images
    /// that moved, `ask` whether the question may still be asked.
    pub(crate) fn project_load(&mut self, file: &Path, relink: Option<PathBuf>, ask: bool) {
        let doc = match read_project(file) {
            Ok(doc) => doc,
            Err(why) => {
                self.project_error("Project Load Error", &why);
                return;
            }
        };
        let stem = stem_of(file);
        let base_dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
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
        let resolve = |v: &Value| -> Option<PathBuf> {
            direct(v).or_else(|| relinked.get(&source_name(v).to_lowercase()).cloned()).filter(|p| p.is_file())
        };
        let sources = views.iter().map(resolve).collect();
        // The snapshots: the folder in the file, else the one of this project in the project
        // root, else beside the file; the first that holds an image of the project.
        let named = doc.get("snapshotDir").and_then(Value::as_str).unwrap_or_default();
        let folders = [
            PathBuf::from(named),
            self.session.engine.workspace_projects_dir().join(format!("{stem}_data")),
            base_dir.join(format!("{stem}_data")),
        ];
        let holds =
            |d: &PathBuf| views.iter().filter_map(|v| v.get("currentSnapshot").and_then(Value::as_str)).any(|n| d.join(n).is_file());
        let data_dir = folders.iter().filter(|d| !d.as_os_str().is_empty()).find(|d| holds(d)).unwrap_or(&folders[0]).clone();
        // The images are read now. A state of the history stays in its file until it is needed,
        // unless the project was written before the files told their size.
        let files = doc.get("files").cloned().unwrap_or(Value::Null);
        let mut tasks: Vec<(Task, u64)> = Vec::new();
        for v in &views {
            let current = v.get("currentSnapshot").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from);
            let steps = strings(v, "undoSnapshots").into_iter().chain(strings(v, "redoSnapshots"));
            for name in current.into_iter().chain(steps.filter(|n| look_of(&files, n).is_none())) {
                let bytes = std::fs::metadata(data_dir.join(&name)).map_or(0, |m| m.len());
                tasks.push((Task::Read { name }, 2 * bytes));
            }
        }
        let work = Loading { file: file.to_path_buf(), root: doc, sources, frames: std::collections::HashMap::new() };
        self.show_console_temporarily(4.0);
        self.start_project_job(ProjectJob::new(Work::Load(Box::new(work)), data_dir, tasks));
    }

    /// The images of a project are read: its windows open with their histories.
    pub(crate) fn project_restore(&mut self, l: Loading, data_dir: &Path) {
        let Loading { file, root: doc, sources, mut frames } = l;
        let views: Vec<Value> = doc.get("images").and_then(Value::as_array).cloned().unwrap_or_default();
        let files = doc.get("files").cloned().unwrap_or(Value::Null);
        self.recent.add_project(&file);
        for (v, source) in views.iter().zip(sources) {
            let title = v.get("title").and_then(Value::as_str).unwrap_or("Untitled").to_string();
            let current = v.get("currentSnapshot").and_then(Value::as_str).unwrap_or_default().to_string();
            if current.is_empty() {
                continue;
            }
            let look = look_of(&files, &current);
            let (image, mask) = match frames.remove(&current) {
                Some(mut frame) => {
                    look.iter().for_each(|l| l.dress(&mut frame.image));
                    if look.is_some_and(|l| l.masked) && frame.mask.is_none() {
                        let text = crate::l10n::t("'%1': the mask of the image is missing from the project.").replace("%1", &title);
                        self.session.log(LogLevel::Warning, text);
                    }
                    (frame.image, frame.mask)
                }
                // The snapshot is missing: the source image, as it was opened.
                None => match source.as_ref().map(astrot_io::load_plan) {
                    Some(Ok(img)) => {
                        let text = crate::l10n::t("'%1': the image is missing from the project, and its source file was opened instead.");
                        self.session.log(LogLevel::Warning, text.replace("%1", &title));
                        (img, None)
                    }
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
            let whole = data_dir.join(&current).is_file();
            // The states nearest to the image come last: the ones before a missing state cannot
            // be reached any more.
            let mut lost = 0usize;
            let mut states = |names: Vec<String>, labels: Vec<String>, entries: Vec<String>, kinds: Vec<String>| -> Vec<Snapshot> {
                let total = names.len();
                let mut out: Vec<Snapshot> = names
                    .iter()
                    .enumerate()
                    .rev()
                    .map_while(|(i, name)| {
                        let state = match look_of(&files, name) {
                            Some(look) => State::in_project(&data_dir.join(name), &data_dir.join(mask_file(name)), look)?,
                            None => frames.remove(name).map(|f| State::new(f.image, f.mask))?,
                        };
                        Some(Snapshot {
                            label: labels.get(i).cloned().unwrap_or_default(),
                            state,
                            entry: entries.get(i).filter(|e| !e.is_empty()).cloned(),
                            kind: kinds.get(i).map(|k| step_kind(k)).unwrap_or_default(),
                        })
                    })
                    .collect();
                out.reverse();
                lost += total - out.len();
                out
            };
            let undone = strings(v, "undoSnapshots").len();
            let undo = states(strings(v, "undoSnapshots"), strings(v, "undoLabels"), Vec::new(), strings(v, "undoKinds"));
            let redo = states(strings(v, "redoSnapshots"), strings(v, "redoLabels"), strings(v, "redoEntries"), strings(v, "redoKinds"));
            if lost > 0 {
                let text = crate::l10n::t(
                    "'%1': some states of the history are missing from the project, and %2 steps cannot be reached any more.",
                );
                self.session.log(LogLevel::Warning, text.replace("%1", &title).replace("%2", &lost.to_string()));
            }
            let before = v.get("stepsBefore").and_then(Value::as_u64).unwrap_or(0) as usize + undone - undo.len();
            let history = strings(v, "history");
            let modified = v.get("modified").and_then(Value::as_bool).unwrap_or(false);
            if let Some(d) = self.session.docs.iter_mut().find(|d| d.id == id) {
                d.mask = mask;
                d.undo = undo;
                d.redo = redo;
                d.history = history;
                d.dropped = before;
                if whole && look.is_some() {
                    d.saved = Saved::new(data_dir.join(&current)).map(|s| (d.revision, s));
                }
                // `setModified`: a view saved with changes still has them.
                d.clean_revision = if modified { 0 } else { d.revision };
                crate::session::trim_undo(d);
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
        }

        self.set_project_pref_value("active", "1");
        self.set_project_pref_value("dirty", "0");
        self.set_project_pref_value("untitled", "0");
        self.set_project_pref_value("file", &file.display().to_string());
        self.set_project_pref_value("name", &stem_of(&file));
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
        let folder = self.project_pref_value("snapshotDir");
        let folder = Path::new(&folder).file_name().map(|n| n.to_string_lossy().into_owned());
        let same = match folder {
            Some(folder) => folder == format!("{name}_data"),
            None => self.project_pref_value("name") == name || (!file.is_empty() && stem_of(Path::new(&file)) == name),
        };
        let active = self.project_pref_value("active") == "1" && same;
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
        let owner = owner_of(&data_dir);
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
        // A folder that names its project needs no search of the whole home folder.
        if let Some(file) = &owner {
            if file.is_file() && !candidates.contains(file) {
                candidates.push(file.clone());
            }
        } else if let Some(home) = astrot_core::dirs::home() {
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
                    self.recent.forget_project(&f);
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

fn kind_name(k: crate::session::StepKind) -> &'static str {
    match k {
        crate::session::StepKind::Tool => "tool",
        crate::session::StepKind::Line => "line",
        crate::session::StepKind::Mask => "mask",
    }
}

fn step_kind(name: &str) -> crate::session::StepKind {
    match name {
        "line" => crate::session::StepKind::Line,
        "mask" => crate::session::StepKind::Mask,
        _ => crate::session::StepKind::Tool,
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
            d.undo.push(Snapshot::new("half", d.image.clone(), Some(vec![1.0; 48].into()), crate::session::StepKind::Line));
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
        assert_eq!(first.undo[0].kind, crate::session::StepKind::Line);
        let before = first.undo[0].state.frame().unwrap();
        assert_eq!(before.image.data(), a.data());
        assert_eq!(before.mask.as_deref(), Some(&vec![1.0f32; 48]));
        assert_eq!(first.history, vec!["half".to_string()]);
        assert_eq!(app.session.engine.prefs.get("project.name").map(String::as_str), Some("proj"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("astrot_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        Folder(dir)
    }

    fn host(dir: &Folder) -> AstroTApp {
        let mut app = AstroTApp::new().without_splash();
        app.session.engine.prefs.insert("paths/project_root".into(), dir.0.join("root").display().to_string());
        app.session.engine.cwd.clone_from(&dir.0);
        app
    }

    /// An image read from a picture (first row on top, 16 bits), with `steps` steps of history.
    fn picture(app: &mut AstroTApp, value: f32, steps: usize) -> u64 {
        let mut img = astrot_core::Image::from_planar(8, 6, 1, (0..48).map(|i| value + i as f32 / 1000.0).collect()).unwrap();
        img.meta.display_top_down = true;
        img.meta.source_format = Some(astrot_core::SampleFormat::U16);
        let doc = app.session.add_image("same", img, None);
        app.show_doc(doc);
        (0..steps).for_each(|_| drop(app.session.apply(doc, "neg", &json!({})).unwrap()));
        doc
    }

    fn values(app: &AstroTApp) -> Vec<f32> {
        app.session.docs[0].image.data().to_vec()
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> =
            std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        out.sort();
        out
    }

    #[test]
    fn projects_of_the_same_name_keep_their_own_images() {
        let dir = folder("same_name");
        for (f, v) in [("a", 0.1), ("b", 0.8), ("a", 0.2)] {
            let mut app = host(&dir);
            picture(&mut app, v, 1);
            app.project_write(&dir.0.join(f).join("m42.astrotproj"), None);
        }
        assert_eq!(files_in(&dir.0.join("root")), ["m42_2_data", "m42_data"]);
        for (f, v) in [("a", 0.2f32), ("b", 0.8)] {
            let mut app = host(&dir);
            app.project_load(&dir.0.join(f).join("m42.astrotproj"), None, false);
            assert!((app.session.docs[0].image.data()[0] - (1.0 - v)).abs() < 1e-6, "{f}");
            let first = |v: f32| (0..48).map(|i| v + i as f32 / 1000.0).collect::<Vec<f32>>();
            let meta = &app.session.docs[0].image.meta;
            assert_eq!((meta.display_top_down, meta.source_format), (true, Some(astrot_core::SampleFormat::U16)));
            app.session.undo(app.session.docs[0].id).unwrap();
            assert_eq!(values(&app), first(v), "every row in its place");
            let meta = &app.session.docs[0].image.meta;
            assert_eq!((meta.display_top_down, meta.source_format), (true, Some(astrot_core::SampleFormat::U16)));
        }
        // a copy of the project file saves in a folder of its own
        std::fs::copy(dir.0.join("a/m42.astrotproj"), dir.0.join("b/copy.astrotproj")).unwrap();
        let mut app = host(&dir);
        app.project_load(&dir.0.join("b/copy.astrotproj"), None, false);
        app.project_write(&dir.0.join("b/copy.astrotproj"), None);
        assert_eq!(files_in(&dir.0.join("root")), ["copy_data", "m42_2_data", "m42_data"]);
    }

    #[test]
    fn a_save_that_fails_leaves_the_project_and_the_changes() {
        let dir = folder("failed_save");
        let mut app = host(&dir);
        let doc = picture(&mut app, 0.1, 1);
        let file = dir.0.join("a/p.astrotproj");
        app.project_write(&file, None);
        assert!(!app.session.is_modified(doc));
        let (text, before) = (std::fs::read_to_string(&file).unwrap(), files_in(&dir.0.join("root/p_data")));
        // the image is closed while its state still has to be written: here its revision moves on
        app.session.apply(doc, "neg", &json!({})).unwrap();
        app.background_jobs = true;
        app.project_write(&file, Some(ProjectStep::Close));
        assert!(app.no_project_job().is_err());
        app.session.apply(doc, "neg", &json!({})).unwrap();
        app.end_project_job();
        assert!(app.session.is_modified(doc) && app.session.docs.len() == 1, "nothing is closed");
        assert!(matches!(app.message_box.as_ref().map(|m| &m.topic), Some(Topic::Notice)));
        assert_eq!((std::fs::read_to_string(&file).unwrap(), files_in(&dir.0.join("root/p_data"))), (text.clone(), before.clone()));
        // stopped by the user
        app.project_write(&file, None);
        app.stop_work();
        app.end_project_job();
        assert_eq!((std::fs::read_to_string(&file).unwrap(), files_in(&dir.0.join("root/p_data"))), (text, before));
        // and at last saved: the old files go, and only the new states were written
        app.project_write(&file, None);
        app.end_project_job();
        assert!(!app.session.is_modified(doc));
        let now = files_in(&dir.0.join("root/p_data"));
        assert_eq!(now.iter().filter(|n| n.starts_with("view_")).count(), 4, "{now:?}");
        let want = values(&app);
        let mut b = host(&dir);
        b.project_load(&file, None, false);
        assert_eq!((values(&b), b.session.docs[0].undo.len()), (want.clone(), 3));
        // saved again without a change, no file is written
        b.project_write(&file, None);
        assert_eq!(files_in(&dir.0.join("root/p_data")), now);
        (0..3).for_each(|_| drop(b.session.undo(b.session.docs[0].id).unwrap()));
        assert!((values(&b)[0] - 0.1).abs() < 1e-6);
    }

    #[test]
    fn missing_states_and_broken_files_are_told() {
        let dir = folder("gaps");
        let mut app = host(&dir);
        picture(&mut app, 0.1, 5);
        let file = dir.0.join("a/gap.astrotproj");
        app.project_write(&file, None);
        std::fs::remove_file(dir.0.join("root/gap_data/view_0000_same_undo_001.fits")).unwrap();
        let mut b = host(&dir);
        b.project_load(&file, None, false);
        let d = &b.session.docs[0];
        assert_eq!((d.undo.len(), d.dropped, d.current_step()), (3, 2, 5), "only what follows the missing state can be reached");
        assert!(b.session.log.iter().any(|l| l.level == LogLevel::Warning && l.text.contains("same")));
        assert_eq!(crate::app::state_names(d).len(), 4);
        // a file that is no project closes nothing
        std::fs::write(dir.0.join("a/broken.astrotproj"), "{").unwrap();
        for name in ["broken", "absent"] {
            b.message_box = None;
            b.project_file_chosen(BrowserMode::ProjectOpen, dir.0.join(format!("a/{name}.astrotproj")).display().to_string());
            assert!(b.session.docs.len() == 1 && b.message_box.is_some(), "{name}");
        }
        // a project chosen among the recent ones asks about the changes of the open one
        let docs = &mut b.session.docs;
        docs[0].clean_revision = docs[0].revision;
        b.set_project_pref_value("dirty", "1");
        b.message_box = None;
        b.project_file_chosen(BrowserMode::ProjectOpen, file.display().to_string());
        assert!(matches!(b.message_box.as_ref().map(|m| &m.topic), Some(Topic::ProjectSave(ProjectStep::OpenFile(_)))));
        b.message_box = None;
        b.project_save_answered(ProjectStep::OpenFile(file.display().to_string()), Answer::Discard);
        assert_eq!((b.session.docs.len(), b.project_pref_value("dirty").as_str()), (1, "0"));
    }

    #[test]
    fn a_project_written_before_reads_all_its_history() {
        let dir = folder("older");
        let mut app = host(&dir);
        picture(&mut app, 0.1, 3);
        let file = dir.0.join("a/old.astrotproj");
        app.project_write(&file, None);
        let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        doc.as_object_mut().unwrap().remove("files");
        std::fs::write(&file, doc.to_string()).unwrap();
        std::fs::remove_file(dir.0.join("root/old_data/project.txt")).unwrap();
        let mut b = host(&dir);
        b.project_load(&file, None, false);
        assert_eq!((values(&b), b.session.docs[0].undo.len()), (values(&app), 3));
        b.project_write(&file, None);
        assert_eq!(files_in(&dir.0.join("root")), ["old_data"], "it keeps its folder");
        assert_eq!(files_in(&dir.0.join("root/old_data")).iter().filter(|n| n.starts_with("view_")).count(), 4);
    }

    #[test]
    fn a_project_saved_under_another_name_takes_its_checkpoints() {
        let dir = folder("checkpoints");
        let mut app = host(&dir);
        let doc = picture(&mut app, 0.1, 1);
        app.project_write(&dir.0.join("a/one.astrotproj"), None);
        app.session.exec_line(Some(doc), "checkpoint_save -name=start").unwrap();
        app.project_write(&dir.0.join("b/two.astrotproj"), None);
        let two = read_project(&dir.0.join("b/two.astrotproj")).unwrap();
        let name = two["checkpoints"][0]["file"].as_str().unwrap().to_string();
        assert!(dir.0.join("root/two_data").join(&name).is_file() && dir.0.join("root/one_data").join(name).is_file());
    }
}
