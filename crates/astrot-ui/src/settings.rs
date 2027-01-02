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

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use astrot_core::SampleFormat;
use astrot_stretch::display::DisplayMode;

use crate::l10n::Lang;

/// The engine `set16bits` / `set32bits` save format selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveBits {
    Bits16,
    Bits32F,
}

fn already_done() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    // General (the reference)
    /// `general/language`: System / en / it / es / fr / de.
    pub language: Lang,
    /// `general/check_updates`.
    pub check_updates: bool,
    /// `general/show_welcome`.
    pub show_welcome: bool,
    /// The First Steps card was followed or closed. A settings file without the value is the one
    /// of somebody who already knows AstroT.
    #[serde(default = "already_done")]
    pub first_steps_done: bool,
    /// Warn about the settings and the masters before a stacking or a calibration.
    pub run_warnings: bool,
    /// The folder the Calibration window looks for matching masters in.
    pub masters_dir: String,
    /// The functions of the start panel of the workspace, by name; empty for the default ones.
    pub start_panel: Vec<String>,
    /// No time limit on the long operations (AI tools, plate solving, model and database
    /// downloads): off by default, they stop after a generous deadline (never under half an
    /// hour, `limits::FLOOR`); on, they run for as long as they need (`core.no_time_limits`).
    pub no_time_limits: bool,
    // Display (the reference)
    /// `display/default_stretch` (used for documents opened after the change).
    pub default_stretch: DisplayMode,
    /// `display/24bit_stf` (smoother gradients of the linked autostretch preview).
    pub stf_24bit: bool,
    /// `display/hide_magnifier`.
    pub hide_magnifier: bool,
    /// "What would you like to do?" in the workspace.
    pub show_start_panel: bool,
    /// `Console/autoOpen` ("Auto-open console on log", default true).
    pub console_auto_open: bool,
    /// Windows: a console window opens with the application, printing the log and running the
    /// commands typed in it (off by default; the Console panel has its own command line).
    pub console_window: bool,
    /// `RightSidebar/hideMinimizedViews` ("Hide minimized views", default false):
    /// shaded sub-windows disappear from the MDI area and from the Previews list.
    pub hide_minimized_views: bool,
    // Colour management (the reference)
    /// `color/workspace_profile`: sRGB / AdobeRGB / ProPhotoRGB / LinearRGB.
    pub workspace_profile: String,
    /// `color/auto_conversion_mode`: Ask / Never / Always.
    pub auto_conversion: String,
    // Paths and integrations (the reference)
    /// `paths/graxpert`.
    pub graxpert_path: String,
    /// `paths/starnet`.
    pub starnet_path: String,
    /// The ASTAP executable of the ASTAP plate solver (`core.astap_exe`); AstroT does not ship
    /// ASTAP, the native solver is the default.
    pub astap_exe: String,
    /// `paths/astap_database` (the ASTAP database directory).
    pub astap_database: String,
    /// `paths/astap_extra`, additional ASTAP command line parameters.
    pub astap_extra_args: String,
    /// `paths/project_root`.
    pub project_root: String,
    // Engine (the engine `setcpu`/`setext`/`set16bits|set32bits`, swap; the engine model directory).
    /// The engine `setcpu`: worker threads for parallel commands; 0 means every core.
    pub threads: usize,
    /// The engine `setext`: default FITS extension for bare names.
    pub fits_ext: String,
    /// The engine `set16bits` / `set32bits`: sample format used by `save` (32-bit float is the
    /// default of the engine and of AstroT).
    pub save_format: SaveBits,
    // RCAstro: the executable and the compute device. The licenses are activated by the CLI
    // itself and never stored here.
    /// The engine `rcastro.exe_path`.
    pub rcastro_exe: String,
    /// The engine `rcastro.engine` default compute device (auto/gpu/cpu/gpuN).
    pub rcastro_engine: String,
    /// Extra user scripts directory for the Script Browser (the engine user scripts folders).
    pub scripts_dir: String,
    // Stacking defaults: the Image Stacking and Planet Stacking windows open on these. They are
    // the engine's (`settings.c`: Winsorized rejection, additive with scaling; drizzle scale 1).
    /// Default rejection: "none", "percentile", "sigma", "mad", "median", "winsorized",
    /// "linear", "gesd".
    pub stack_rejection: String,
    /// Default normalisation: "none", "additive", "multiplicative", "additive+scaling",
    /// "multiplicative+scaling".
    pub stack_norm: String,
    /// Default output scale of the drizzle (engine: 1.0, from 0.1 to 3).
    pub drizzle_scale: f64,
    /// Percentage of the best frames the planet stacking keeps (1 .. 100).
    pub planet_stack_percent: u32,
    /// Version of the stacking defaults: the values written before they reached the windows
    /// (version 0) never had an effect, so they are set to the engine's once.
    #[serde(default)]
    pub stack_defaults_version: u32,
}

/// The index of `name` in the rejection list of the Image Stacking window.
pub(crate) fn rejection_index(name: &str) -> usize {
    ["none", "percentile", "sigma", "mad", "median", "winsorized", "linear", "gesd"].iter().position(|n| *n == name).unwrap_or(5)
}

/// The index of `name` in the normalisation list of the Image Stacking window.
pub(crate) fn norm_index(name: &str) -> usize {
    ["none", "additive", "multiplicative", "additive+scaling", "multiplicative+scaling"].iter().position(|n| *n == name).unwrap_or(3)
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Lang::System,
            check_updates: true,
            show_welcome: true,
            first_steps_done: false,
            run_warnings: true,
            masters_dir: String::new(),
            start_panel: Vec::new(),
            no_time_limits: false,
            // The applied default of the display toolbar: images open in linked Auto Stretch.
            // (the reference's Settings combo prefills "Linear" only for a missing key; every stored
            // value wins here and the combo defaults to the live application default.)
            default_stretch: DisplayMode::AutoStretch,
            stf_24bit: true,
            hide_magnifier: false,
            show_start_panel: true,
            console_auto_open: true,
            console_window: false,
            hide_minimized_views: false,
            workspace_profile: "sRGB".into(),
            auto_conversion: "Ask".into(),
            graxpert_path: String::new(),
            starnet_path: String::new(),
            astap_exe: String::new(),
            astap_database: String::new(),
            astap_extra_args: String::new(),
            project_root: String::new(),
            threads: 0,
            fits_ext: "fit".into(),
            save_format: SaveBits::Bits32F,
            rcastro_exe: String::new(),
            rcastro_engine: "auto".into(),
            scripts_dir: String::new(),
            stack_rejection: "winsorized".into(),
            stack_norm: "additive+scaling".into(),
            drizzle_scale: 1.0,
            planet_stack_percent: 20,
            stack_defaults_version: 1,
        }
    }
}

/// The outcome of reading the settings file: the settings, the reason they could not be
/// read as a file of settings (if any), and the path the damaged file was preserved under.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SettingsLoad {
    pub(crate) settings: AppSettings,
    pub(crate) problem: Option<String>,
    pub(crate) preserved: Option<PathBuf>,
}

#[cfg(test)]
impl SettingsLoad {
    /// Whether the file existed but could not be used.
    pub(crate) fn is_damaged(&self) -> bool {
        self.problem.is_some()
    }
}

/// The backup name of the settings file (`settings.json.bak`).
/// The RCAstro license emails and keys that versions up to 1.0.1 kept in the settings.
const LICENCE_FIELDS: [&str; 6] =
    ["rcastro_bxt_email", "rcastro_bxt_key", "rcastro_sxt_email", "rcastro_sxt_key", "rcastro_nxt_email", "rcastro_nxt_key"];

/// Remove the license fields an older version saved in a settings file (or its backup), at once
/// and without a backup copy: the CLI keeps its own activation, so they serve nothing and should
/// not stay on disk. A file that does not parse is left as it is; nothing of it is logged.
fn purge_license_fields(path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    if !LICENCE_FIELDS.iter().any(|k| text.contains(k)) {
        return;
    }
    let Ok(serde_json::Value::Object(mut map)) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    let before = map.len();
    for k in LICENCE_FIELDS {
        map.remove(k);
    }
    if map.len() != before
        && let Ok(clean) = serde_json::to_string_pretty(&serde_json::Value::Object(map))
    {
        let _ = astrot_core::atomic::write_atomic(path, clean.as_bytes());
    }
}

fn backup_path(path: &std::path::Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".bak");
    path.with_file_name(name)
}

/// Copy a settings file that does not parse aside, so the user can inspect or repair it.
///
/// The copy carries a timestamp and a longer damaged file never overwrites an earlier
/// copy of the same text: the first broken file of a session is the one worth keeping.
fn preserve_broken_settings(path: &std::path::Path, text: &str) -> Option<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".broken-{stamp}"));
    let target = path.with_file_name(name);
    // The same damaged text is already preserved: do not multiply the copies.
    if let Ok(existing) = std::fs::read_dir(path.parent().unwrap_or(std::path::Path::new("."))) {
        for entry in existing.flatten() {
            let candidate = entry.path();
            let name = candidate.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if name.starts_with("settings.json.broken-") && std::fs::read(&candidate).is_ok_and(|bytes| bytes == text.as_bytes()) {
                return Some(candidate);
            }
        }
    }
    std::fs::write(&target, text).ok().map(|()| target)
}

impl AppSettings {
    /// Directory of the settings file: `$ASTROT_CONFIG`, else `~/.config/astrot` on Unix (the path
    /// of Qt's QSettings) and `%APPDATA%\astrot` on Windows.
    fn config_dir() -> PathBuf {
        std::env::var("ASTROT_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|_| astrot_core::dirs::config_home().unwrap_or_else(|| PathBuf::from(".config")).join("astrot"))
    }

    /// Path of the JSON settings file.
    pub(crate) fn config_path() -> PathBuf {
        Self::config_dir().join("settings.json")
    }

    /// Load with the report of what happened to the file: the settings and, when the file
    /// could not be read as settings, the text of the error and the path the damaged file
    /// was preserved under. The window keeps the report to log the damage once at start-up
    /// (see `AstroTApp::new`); `load` would drop it, and the defaults would be a silent reset.
    pub(crate) fn load_report() -> SettingsLoad {
        Self::load_from(&Self::config_path())
    }

    /// Load from an explicit path (the test hook; `load` uses the config path).
    ///
    /// A file that is not valid JSON, or that holds a value of another shape, is copied
    /// aside as `settings.json.broken-<timestamp>` (the first time only: later runs keep
    /// that copy instead of overwriting it with the same damaged text) and the defaults are
    /// returned with the reason. The migration of an older file runs on the values that
    /// were read, so a settings file of an older version is upgraded in memory and written
    /// back on the next save.
    pub(crate) fn load_from(path: &std::path::Path) -> SettingsLoad {
        purge_license_fields(path);
        purge_license_fields(&backup_path(path));
        let Ok(text) = std::fs::read_to_string(path) else {
            return SettingsLoad { settings: Self::default(), problem: None, preserved: None };
        };
        let parsed = serde_json::from_str::<Self>(&text);
        let (mut settings, problem, preserved) = match parsed {
            Ok(s) => (s, None, None),
            Err(err) => {
                let preserved = preserve_broken_settings(path, &text);
                match Self::salvage(&text) {
                    // a value another version wrote in a shape this one does not know: only that
                    // value goes back to its default, every other setting is kept
                    Some((s, lost)) => (
                        s,
                        Some(format!("These settings could not be read and are back to their defaults: {}", lost.join(", "))),
                        preserved,
                    ),
                    None => (
                        Self::default(),
                        Some(format!("The settings file could not be read, every setting is back to its default: {err}")),
                        preserved,
                    ),
                }
            }
        };
        if settings.stack_defaults_version < 1 {
            let d = Self::default();
            settings.stack_rejection = d.stack_rejection;
            settings.stack_norm = d.stack_norm;
            settings.drizzle_scale = d.drizzle_scale;
            settings.planet_stack_percent = d.planet_stack_percent;
            settings.stack_defaults_version = d.stack_defaults_version;
        }
        settings.native_paths();
        SettingsLoad { settings, problem, preserved }
    }

    /// The folders and the programs written with the separator of the system.
    pub(crate) fn native_paths(&mut self) {
        for path in [
            &mut self.masters_dir,
            &mut self.graxpert_path,
            &mut self.starnet_path,
            &mut self.astap_exe,
            &mut self.astap_database,
            &mut self.project_root,
            &mut self.rcastro_exe,
            &mut self.scripts_dir,
        ] {
            *path = astrot_core::paths::native_text(path);
        }
    }

    /// The settings of a file that holds a JSON object but does not read as a whole: each value
    /// is taken on its own, and the names of the ones that could not be read are returned.
    fn salvage(text: &str) -> Option<(Self, Vec<String>)> {
        let serde_json::Value::Object(file) = serde_json::from_str::<serde_json::Value>(text).ok()? else { return None };
        let serde_json::Value::Object(mut merged) = serde_json::to_value(Self::default()).ok()? else { return None };
        let mut lost = Vec::new();
        for (key, value) in file {
            let before = merged.insert(key.clone(), value);
            if serde_json::from_value::<Self>(serde_json::Value::Object(merged.clone())).is_err() {
                match before {
                    Some(old) => merged.insert(key.clone(), old),
                    None => merged.remove(&key),
                };
                lost.push(key);
            }
        }
        serde_json::from_value::<Self>(serde_json::Value::Object(merged)).ok().map(|s| (s, lost))
    }

    /// Persist the settings; creates the config directory if needed. Returns the file path.
    pub(crate) fn save(&self) -> Result<PathBuf, String> {
        let dir = Self::config_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = Self::config_path();
        self.save_to(&path)
    }

    /// Persist to an explicit path (the test hook; `save` uses the config path).
    ///
    /// The write is atomic (temporary file, flush, rename) and keeps the previous file as
    /// `settings.json.bak`: a crash during the save cannot leave a truncated settings file
    /// behind, and the backup is what the user or a future load falls back to.
    pub(crate) fn save_to(&self, path: &std::path::Path) -> Result<PathBuf, String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if path.is_file() {
            let backup = backup_path(path);
            // A failed copy of the previous file must not stop the save: the atomic write
            // still protects the new one.
            let _ = std::fs::copy(path, backup);
        }
        astrot_core::atomic::write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())?;
        Ok(path.to_path_buf())
    }

    /// The engine sample format corresponding to `save_format` (16u or 32f).
    pub(crate) fn sample_format(&self) -> SampleFormat {
        match self.save_format {
            SaveBits::Bits16 => SampleFormat::U16,
            SaveBits::Bits32F => SampleFormat::F32,
        }
    }

    /// Apply the settings of the engine (`setcpu`, `setext`, save format) to a live engine.
    pub(crate) fn apply_to_engine(&self, engine: &mut astrot_engine::Engine) {
        engine.threads = if self.threads == 0 { None } else { Some(self.threads) };
        astrot_core::host::limit_cores(engine.threads);
        if !self.fits_ext.trim().is_empty() {
            engine.fits_ext = self.fits_ext.trim().to_string();
        }
        engine.save_format = self.sample_format();
        // The reference Paths and Integrations -> the engine preferences the runners read
        // (`core.graxpert_path`, `core.starnet_exe`, the ASTAP database folder) and the
        // the engine RCAstro keys (`rcastro.*`), so a path typed once in the Settings window
        // reaches the command line helpers exactly like QSettings reaches them in the
        // references.
        let mut push = |key: &str, val: &str| {
            let v = val.trim();
            if v.is_empty() {
                engine.prefs.remove(key);
            } else {
                engine.prefs.insert(key.to_string(), v.to_string());
            }
        };
        push("core.graxpert_path", &self.graxpert_path);
        push("core.starnet_exe", &self.starnet_path);
        // The platesolve command reads `core.astap_db` and the reference's `paths.astap_extra` group.
        push("core.astap_exe", &self.astap_exe);
        push("core.astap_db", &self.astap_database);
        push("paths.astap_extra", &self.astap_extra_args);
        push("paths/project_root", &self.project_root);
        push("rcastro.exe_path", &self.rcastro_exe);
        push("rcastro.engine", &self.rcastro_engine);
        engine.prefs.insert(astrot_engine::limits::PREF.into(), if self.no_time_limits { "1" } else { "0" }.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The license emails and keys of an older version leave the settings file and its backup on
    /// the first load; every other setting stays.
    #[test]
    fn old_license_fields_are_removed() {
        let dir = std::env::temp_dir().join(format!("astrot_lic_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.json");
        let old = r#"{"rcastro_exe":"C:/rc/rc-astro.exe","rcastro_bxt_email":"a@b.c","rcastro_bxt_key":"1111-2222","threads":3}"#;
        std::fs::write(&path, old).expect("write");
        std::fs::write(backup_path(&path), old).expect("write");
        let loaded = AppSettings::load_from(&path);
        assert_eq!(loaded.settings.rcastro_exe, astrot_core::paths::native_text("C:/rc/rc-astro.exe"));
        assert_eq!(loaded.settings.threads, 3);
        for f in [path.clone(), backup_path(&path)] {
            let text = std::fs::read_to_string(&f).expect("read");
            assert!(!text.contains("a@b.c") && !text.contains("1111-2222") && !text.contains("rcastro_bxt"), "{text}");
            assert!(text.contains("rc-astro.exe"), "{text}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn settings_roundtrip_and_defaults_apply_to_engine() {
        let path = std::env::temp_dir().join(format!("astrot_cfg_{}.json", std::process::id()));
        std::fs::remove_file(&path).ok();
        let loaded_first = AppSettings::load_from(&path);
        assert_eq!(loaded_first.settings, AppSettings::default(), "missing file gives the defaults");
        assert!(!loaded_first.is_damaged(), "a missing file is not a damaged one");
        let s = AppSettings {
            language: crate::l10n::Lang::It,
            threads: 4,
            fits_ext: "fits".into(),
            save_format: SaveBits::Bits32F,
            ..AppSettings::default()
        };
        s.save_to(&path).expect("settings persist");
        assert!(path.exists());
        let back = AppSettings::load_from(&path).settings;
        assert_eq!(back, s, "JSON roundtrip keeps every field");
        let mut engine = astrot_engine::Engine::new();
        back.apply_to_engine(&mut engine);
        assert_eq!(engine.threads, Some(4));
        assert_eq!(engine.fits_ext, "fits");
        assert_eq!(engine.save_format, SampleFormat::F32);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn partial_json_keeps_defaults_for_missing_keys() {
        let path = std::env::temp_dir().join(format!("astrot_cfg_partial_{}.json", std::process::id()));
        std::fs::write(&path, r#"{"language":"it","threads":2}"#).expect("test fixture");
        let s = AppSettings::load_from(&path).settings;
        assert_eq!(s.language, crate::l10n::Lang::It);
        assert_eq!(s.threads, 2);
        assert_eq!(s.planet_stack_percent, 20, "missing keys take the defaults");
        assert!(s.check_updates);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn the_stacking_defaults_written_before_they_were_used_become_sirils() {
        let dir = std::env::temp_dir().join(format!("astrot_settings_stack_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        // A file of the version that saved the defaults without using them.
        std::fs::write(&path, r#"{"stack_rejection":"sigma","stack_norm":"additive","drizzle_scale":1.0,"planet_stack_percent":25}"#)
            .unwrap();
        let s = AppSettings::load_from(&path).settings;
        assert_eq!((s.stack_rejection.as_str(), s.stack_norm.as_str(), s.planet_stack_percent), ("winsorized", "additive+scaling", 20));
        assert_eq!((rejection_index(&s.stack_rejection), norm_index(&s.stack_norm)), (5, 3));
        // A choice made with the defaults in use stays.
        std::fs::write(&path, r#"{"stack_rejection":"mad","stack_norm":"none","stack_defaults_version":1}"#).unwrap();
        let s = AppSettings::load_from(&path).settings;
        assert_eq!((s.stack_rejection.as_str(), s.stack_norm.as_str()), ("mad", "none"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A settings file that does not parse is kept aside and the defaults come back with
    /// the reason; a second load keeps the same copy instead of writing another one.
    #[test]
    fn a_damaged_settings_file_is_preserved_once_and_reported() {
        let dir = std::env::temp_dir().join(format!("astrot_settings_broken_{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{not json").unwrap();
        let first = AppSettings::load_from(&path);
        assert!(first.is_damaged());
        assert_eq!(first.settings, AppSettings::default());
        let preserved = first.preserved.clone().expect("the damaged file is kept");
        assert_eq!(std::fs::read_to_string(&preserved).unwrap(), "{not json");
        let second = AppSettings::load_from(&path);
        assert_eq!(second.preserved, Some(preserved), "the same copy is reported, a new one is not made");
        let copies = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".broken-")).count();
        assert_eq!(copies, 1, "one preserved copy per damaged text");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A file of another version keeps every setting this one can read: a value of an unknown
    /// shape goes back to its default alone, a field this version lacks is ignored.
    #[test]
    fn the_settings_of_another_version_survive() {
        let dir = std::env::temp_dir().join(format!("astrot_settings_other_{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let text = r#"{"graxpert_path":"D:/AI/GraXpert.exe","starnet_path":"D:/AI/starnet2.exe","threads":6,
            "check_updates":false,"default_stretch":"SomeFutureMode","a_future_setting":[1,2,3]}"#;
        std::fs::write(&path, text).unwrap();
        let load = AppSettings::load_from(&path);
        let s = load.settings;
        assert_eq!(s.graxpert_path, astrot_core::paths::native_text("D:/AI/GraXpert.exe"));
        assert_eq!(s.starnet_path, astrot_core::paths::native_text("D:/AI/starnet2.exe"));
        assert_eq!(s.threads, 6);
        assert!(!s.check_updates);
        assert_eq!(s.default_stretch, AppSettings::default().default_stretch, "the unreadable value alone is reset");
        assert!(load.problem.as_deref().is_some_and(|p| p.contains("default_stretch")), "{:?}", load.problem);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Saving keeps the previous file as `settings.json.bak` and never leaves the settings
    /// file half written: after a save the file parses and the backup holds the older text.
    #[test]
    fn a_save_keeps_the_previous_file_as_a_backup() {
        let dir = std::env::temp_dir().join(format!("astrot_settings_bak_{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let first = AppSettings { threads: 2, ..AppSettings::default() };
        first.save_to(&path).expect("the first save");
        let second = AppSettings { threads: 6, ..AppSettings::default() };
        second.save_to(&path).expect("the second save");
        let back = AppSettings::load_from(&path).settings;
        assert_eq!(back.threads, 6);
        let bak = AppSettings::load_from(&backup_path(&path)).settings;
        assert_eq!(bak.threads, 2, "the backup holds the previous settings");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The folder of the project files chosen in the window reaches the engine, and an empty row
    /// gives the default back.
    #[test]
    fn the_root_of_the_projects_reaches_the_engine() {
        let mut engine = astrot_engine::Engine::new();
        let mut settings = AppSettings { project_root: "/projects".into(), ..AppSettings::default() };
        settings.apply_to_engine(&mut engine);
        assert_eq!(engine.prefs.get("paths/project_root").map(String::as_str), Some("/projects"));
        settings.project_root.clear();
        settings.apply_to_engine(&mut engine);
        assert!(!engine.prefs.contains_key("paths/project_root"));
    }
}
