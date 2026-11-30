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

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use astrot_core::SampleFormat;
use astrot_stretch::display::DisplayMode;

use crate::l10n::Lang;

/// the engine `set16bits` / `set32bits` save format selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveBits {
    Bits16,
    Bits32F,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    // General (TStar)
    /// TStar `general/language`: System / en / it / es / fr / de.
    pub language: Lang,
    /// TStar `general/check_updates`.
    pub check_updates: bool,
    /// TStar `general/show_welcome`.
    pub show_welcome: bool,
    /// No time limit on the long operations (AI tools, plate solving, model and database
    /// downloads): on by default, a slow computer or connection needs more than any fixed
    /// limit; off brings the limits back (`core.no_time_limits`).
    pub no_time_limits: bool,
    // Display (TStar)
    /// TStar `display/default_stretch` (used for documents opened after the change).
    pub default_stretch: DisplayMode,
    /// TStar `display/24bit_stf` (smoother gradients of the linked autostretch preview).
    pub stf_24bit: bool,
    /// TStar `display/hide_magnifier`.
    pub hide_magnifier: bool,
    /// TStar `Console/autoOpen` ("Auto-open console on log", default true).
    pub console_auto_open: bool,
    /// TStar `RightSidebar/hideMinimizedViews` ("Hide minimized views", default false):
    /// shaded sub-windows disappear from the MDI area and from the Previews list.
    pub hide_minimized_views: bool,
    // Colour management (TStar)
    /// TStar `color/workspace_profile`: sRGB / AdobeRGB / ProPhotoRGB / LinearRGB.
    pub workspace_profile: String,
    /// TStar `color/auto_conversion_mode`: Ask / Never / Always.
    pub auto_conversion: String,
    // Paths and integrations (TStar)
    /// TStar `paths/graxpert`.
    pub graxpert_path: String,
    /// TStar `paths/starnet`.
    pub starnet_path: String,
    /// The ASTAP executable of the ASTAP plate solver (`core.astap_exe`); AstroT does not ship
    /// ASTAP, the native solver is the default.
    pub astap_exe: String,
    /// TStar `paths/astap_database` (the ASTAP database directory).
    pub astap_database: String,
    /// TStar `paths/astap_extra`, additional ASTAP command line parameters.
    pub astap_extra_args: String,
    /// TStar `paths/project_root`.
    pub project_root: String,
    // Engine (the engine `setcpu`/`setext`/`set16bits|set32bits`, swap; the engine model directory).
    /// the engine `setcpu`: worker threads for parallel commands; 0 means every core.
    pub threads: usize,
    /// the engine `setext`: default FITS extension for bare names.
    pub fits_ext: String,
    /// the engine `set16bits` / `set32bits`: sample format used by `save` (32-bit float is the
    /// the engine and AstroT engine default).
    pub save_format: SaveBits,
    /// the engine swap directory for sequences; empty means the swap facility stays off.
    pub swap_dir: String,
    /// the engine Cosmic Clarity / RCastro model directory (denoise-cc family scripts honour it).
    pub model_dir: String,
    // RC-Astro (`rcastro.py` QSettings keys): executable, engine and license panels.
    /// the engine `rcastro/exe_path`.
    pub rcastro_exe: String,
    /// the engine `rcastro/engine` default compute device (auto/gpu/cpu/gpuN).
    pub rcastro_engine: String,
    /// the engine `rcastro/bxt_email` and `rcastro/bxt_key` (BlurXTerminator panel).
    pub rcastro_bxt_email: String,
    pub rcastro_bxt_key: String,
    /// the engine `rcastro/sxt_email` and `rcastro/sxt_key` (StarXTerminator panel).
    pub rcastro_sxt_email: String,
    pub rcastro_sxt_key: String,
    /// the engine `rcastro/nxt_email` and `rcastro/nxt_key` (NoiseXTerminator panel).
    pub rcastro_nxt_email: String,
    pub rcastro_nxt_key: String,
    /// Extra user scripts directory for the Script Browser (the engine user scripts folders).
    pub scripts_dir: String,
    // Stacking defaults: the Image Stacking and Planet Stacking windows open on these. They are
    // Siril's (`settings.c`: Winsorized rejection, additive with scaling; drizzle scale 1).
    /// Default rejection: "none", "percentile", "sigma", "mad", "median", "winsorized",
    /// "linear", "gesd".
    pub stack_rejection: String,
    /// Default normalisation: "none", "additive", "multiplicative", "additive+scaling",
    /// "multiplicative+scaling".
    pub stack_norm: String,
    /// Default output scale of the drizzle (Siril: 1.0, from 0.1 to 3).
    pub drizzle_scale: f64,
    /// Percentage of the best frames the planet stacking keeps (1 .. 100).
    pub planet_stack_percent: u32,
    /// Version of the stacking defaults: the values written before they reached the windows
    /// (version 0) never had an effect, so they are set to Siril's once.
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
            no_time_limits: true,
            // The applied default of the display toolbar: images open in linked Auto Stretch.
            // (TStar's Settings combo prefills "Linear" only for a missing key; every stored
            // value wins here and the combo defaults to the live application default.)
            default_stretch: DisplayMode::AutoStretch,
            stf_24bit: true,
            hide_magnifier: false,
            console_auto_open: true,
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
            swap_dir: String::new(),
            model_dir: String::new(),
            rcastro_exe: String::new(),
            rcastro_engine: "auto".into(),
            rcastro_bxt_email: String::new(),
            rcastro_bxt_key: String::new(),
            rcastro_sxt_email: String::new(),
            rcastro_sxt_key: String::new(),
            rcastro_nxt_email: String::new(),
            rcastro_nxt_key: String::new(),
            scripts_dir: String::new(),
            stack_rejection: "winsorized".into(),
            stack_norm: "additive+scaling".into(),
            drizzle_scale: 1.0,
            planet_stack_percent: 20,
            stack_defaults_version: 1,
        }
    }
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

    /// Load the persisted settings; missing files or corrupt JSON fall back to the defaults
    /// for the missing keys (serde(default) keeps forward compatibility).
    pub(crate) fn load() -> Self {
        Self::load_from(&Self::config_path())
    }

    /// Load from an explicit path (the test hook; `load` uses the config path).
    pub(crate) fn load_from(path: &std::path::Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else { return Self::default() };
        let mut s: Self = serde_json::from_str(&text).unwrap_or_default();
        if s.stack_defaults_version < 1 {
            let d = Self::default();
            s.stack_rejection = d.stack_rejection;
            s.stack_norm = d.stack_norm;
            s.drizzle_scale = d.drizzle_scale;
            s.planet_stack_percent = d.planet_stack_percent;
            s.stack_defaults_version = d.stack_defaults_version;
        }
        s
    }

    /// Persist the settings; creates the config directory if needed. Returns the file path.
    pub(crate) fn save(&self) -> Result<PathBuf, String> {
        let dir = Self::config_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = Self::config_path();
        self.save_to(&path)
    }

    /// Persist to an explicit path (the test hook; `save` uses the config path).
    pub(crate) fn save_to(&self, path: &std::path::Path) -> Result<PathBuf, String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())?;
        Ok(path.to_path_buf())
    }

    /// the engine sample format corresponding to `save_format` (16u or 32f).
    pub(crate) fn sample_format(&self) -> SampleFormat {
        match self.save_format {
            SaveBits::Bits16 => SampleFormat::U16,
            SaveBits::Bits32F => SampleFormat::F32,
        }
    }

    /// Apply the engine-side settings (the engine `setcpu`, `setext`, save format) to a live engine.
    pub(crate) fn apply_to_engine(&self, engine: &mut astrot_engine::Engine) {
        engine.threads = if self.threads == 0 { None } else { Some(self.threads) };
        if !self.fits_ext.trim().is_empty() {
            engine.fits_ext = self.fits_ext.trim().to_string();
        }
        engine.save_format = self.sample_format();
        // TStar Paths and Integrations -> the engine preferences the runners read
        // (`core.graxpert_path`, `core.starnet_exe`, the ASTAP database folder) and the
        // the engine RC-Astro keys (`rcastro.*`), so a path typed once in the Settings window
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
        // The platesolve command reads `core.astap_db` and TStar's `paths.astap_extra` group.
        push("core.astap_exe", &self.astap_exe);
        push("core.astap_db", &self.astap_database);
        push("paths.astap_extra", &self.astap_extra_args);
        push("core.cosmic_models_dir", &self.model_dir);
        push("rcastro.exe_path", &self.rcastro_exe);
        push("rcastro.engine", &self.rcastro_engine);
        push("rcastro.bxt_email", &self.rcastro_bxt_email);
        push("rcastro.bxt_key", &self.rcastro_bxt_key);
        push("rcastro.sxt_email", &self.rcastro_sxt_email);
        push("rcastro.sxt_key", &self.rcastro_sxt_key);
        push("rcastro.nxt_email", &self.rcastro_nxt_email);
        push("rcastro.nxt_key", &self.rcastro_nxt_key);
        engine.prefs.insert(astrot_engine::limits::PREF.into(), if self.no_time_limits { "1" } else { "0" }.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_defaults_apply_to_engine() {
        let path = std::env::temp_dir().join(format!("astrot_cfg_{}.json", std::process::id()));
        std::fs::remove_file(&path).ok();
        let loaded_first = AppSettings::load_from(&path);
        assert_eq!(loaded_first, AppSettings::default(), "missing file gives the defaults");
        let s = AppSettings {
            language: crate::l10n::Lang::It,
            threads: 4,
            fits_ext: "fits".into(),
            save_format: SaveBits::Bits32F,
            swap_dir: "/tmp/swap".into(),
            ..AppSettings::default()
        };
        s.save_to(&path).expect("settings persist");
        assert!(path.exists());
        let back = AppSettings::load_from(&path);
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
        let s = AppSettings::load_from(&path);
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
        let s = AppSettings::load_from(&path);
        assert_eq!((s.stack_rejection.as_str(), s.stack_norm.as_str(), s.planet_stack_percent), ("winsorized", "additive+scaling", 20));
        assert_eq!((rejection_index(&s.stack_rejection), norm_index(&s.stack_norm)), (5, 3));
        // A choice made with the defaults in use stays.
        std::fs::write(&path, r#"{"stack_rejection":"mad","stack_norm":"none","stack_defaults_version":1}"#).unwrap();
        let s = AppSettings::load_from(&path);
        assert_eq!((s.stack_rejection.as_str(), s.stack_norm.as_str()), ("mad", "none"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
