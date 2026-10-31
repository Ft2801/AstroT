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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! The per-user directories of the suite, on every system.
//!
//! Unix keeps the layout AstroT has always used: the home directory is `$HOME`, the settings live
//! under `~/.config`, the data under `$XDG_DATA_HOME` or `~/.local/share` and the caches under
//! `$XDG_CACHE_HOME` or `~/.cache`. Windows has no `HOME` on a standard installation, so the home
//! directory is `%USERPROFILE%` and the three locations are the ones of the system: the roaming
//! `%APPDATA%` for the settings and the local `%LOCALAPPDATA%` for the data and the caches.
//!
//! Every function reads the environment through [`Env`], so the rules are tested on any system
//! without touching the environment of the test process.

use std::path::PathBuf;

/// The view of the environment the rules read: the variables and the family of the system.
#[derive(Debug, Clone, Copy)]
pub struct Env<F: Fn(&str) -> Option<String>> {
    /// A variable of the environment, `None` when it is unset.
    pub var: F,
    /// True on Windows, where the system directories replace the Unix layout.
    pub windows: bool,
}

/// The environment of the running process.
pub fn process_env() -> Env<fn(&str) -> Option<String>> {
    Env { var: |name| std::env::var(name).ok(), windows: cfg!(windows) }
}

impl<F: Fn(&str) -> Option<String>> Env<F> {
    /// A variable that is set and not blank.
    fn path(&self, name: &str) -> Option<PathBuf> {
        (self.var)(name).filter(|v| !v.trim().is_empty()).map(PathBuf::from)
    }

    /// The home directory: `$HOME`, else on Windows `%USERPROFILE%`, then
    /// `%HOMEDRIVE%%HOMEPATH%`.
    pub fn home(&self) -> Option<PathBuf> {
        if let Some(home) = self.path("HOME") {
            return Some(home);
        }
        if !self.windows {
            return None;
        }
        if let Some(profile) = self.path("USERPROFILE") {
            return Some(profile);
        }
        match (self.path("HOMEDRIVE"), self.path("HOMEPATH")) {
            (Some(drive), Some(path)) => Some(PathBuf::from(format!("{}{}", drive.display(), path.display()))),
            _ => None,
        }
    }

    /// The directory of the settings: `~/.config` on Unix, `%APPDATA%` on Windows.
    pub fn config_home(&self) -> Option<PathBuf> {
        if self.windows {
            return self.path("APPDATA").or_else(|| self.home().map(|h| h.join("AppData").join("Roaming")));
        }
        self.home().map(|h| h.join(".config"))
    }

    /// The directory of the data: `$XDG_DATA_HOME` or `~/.local/share` on Unix, `%LOCALAPPDATA%`
    /// on Windows.
    pub fn data_home(&self) -> Option<PathBuf> {
        if let Some(dir) = self.path("XDG_DATA_HOME") {
            return Some(dir);
        }
        if self.windows {
            return self.local_app_data();
        }
        self.home().map(|h| h.join(".local").join("share"))
    }

    /// The directory of the caches: `$XDG_CACHE_HOME` or `~/.cache` on Unix, `%LOCALAPPDATA%`
    /// on Windows.
    pub fn cache_home(&self) -> Option<PathBuf> {
        if let Some(dir) = self.path("XDG_CACHE_HOME") {
            return Some(dir);
        }
        if self.windows {
            return self.local_app_data();
        }
        self.home().map(|h| h.join(".cache"))
    }

    fn local_app_data(&self) -> Option<PathBuf> {
        self.path("LOCALAPPDATA").or_else(|| self.home().map(|h| h.join("AppData").join("Local")))
    }
}

/// The home directory of the user (see [`Env::home`]).
pub fn home() -> Option<PathBuf> {
    process_env().home()
}

/// The directory of the settings of the user (see [`Env::config_home`]).
pub fn config_home() -> Option<PathBuf> {
    process_env().config_home()
}

/// The directory of the data of the user (see [`Env::data_home`]).
pub fn data_home() -> Option<PathBuf> {
    process_env().data_home()
}

/// The directory of the caches of the user (see [`Env::cache_home`]).
pub fn cache_home() -> Option<PathBuf> {
    process_env().cache_home()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn env(windows: bool, vars: &[(&str, &str)]) -> Env<impl Fn(&str) -> Option<String>> {
        let map: BTreeMap<String, String> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Env { var: move |name: &str| map.get(name).cloned(), windows }
    }

    #[test]
    fn unix_keeps_the_layout_of_the_suite() {
        let e = env(false, &[("HOME", "/home/ann")]);
        assert_eq!(e.home(), Some(PathBuf::from("/home/ann")));
        assert_eq!(e.config_home(), Some(PathBuf::from("/home/ann").join(".config")));
        assert_eq!(e.data_home(), Some(PathBuf::from("/home/ann").join(".local").join("share")));
        assert_eq!(e.cache_home(), Some(PathBuf::from("/home/ann").join(".cache")));
    }

    #[test]
    fn the_xdg_variables_win_and_a_blank_one_is_ignored() {
        let e = env(false, &[("HOME", "/home/ann"), ("XDG_DATA_HOME", "/data"), ("XDG_CACHE_HOME", "  ")]);
        assert_eq!(e.data_home(), Some(PathBuf::from("/data")));
        assert_eq!(e.cache_home(), Some(PathBuf::from("/home/ann").join(".cache")));
    }

    #[test]
    fn unix_without_home_has_no_directories() {
        let e = env(false, &[("USERPROFILE", "C:\\Users\\ann")]);
        assert_eq!(e.home(), None);
        assert_eq!(e.config_home(), None);
        assert_eq!(e.data_home(), None);
        assert_eq!(e.cache_home(), None);
    }

    #[test]
    fn windows_without_home_uses_the_profile_and_the_system_folders() {
        let e = env(
            true,
            &[
                ("USERPROFILE", "C:\\Users\\ann"),
                ("APPDATA", "C:\\Users\\ann\\AppData\\Roaming"),
                ("LOCALAPPDATA", "C:\\Users\\ann\\AppData\\Local"),
            ],
        );
        assert_eq!(e.home(), Some(PathBuf::from("C:\\Users\\ann")));
        assert_eq!(e.config_home(), Some(PathBuf::from("C:\\Users\\ann\\AppData\\Roaming")));
        assert_eq!(e.data_home(), Some(PathBuf::from("C:\\Users\\ann\\AppData\\Local")));
        assert_eq!(e.cache_home(), Some(PathBuf::from("C:\\Users\\ann\\AppData\\Local")));
    }

    #[test]
    fn windows_falls_back_to_the_drive_and_the_folders_under_the_profile() {
        let e = env(true, &[("HOMEDRIVE", "D:"), ("HOMEPATH", "\\Users\\bob")]);
        let home = PathBuf::from("D:\\Users\\bob");
        assert_eq!(e.home(), Some(home.clone()));
        assert_eq!(e.config_home(), Some(home.join("AppData").join("Roaming")));
        assert_eq!(e.data_home(), Some(home.join("AppData").join("Local")));
    }

    #[test]
    fn windows_with_home_set_keeps_it_as_the_home() {
        let e = env(true, &[("HOME", "C:\\msys\\home\\ann"), ("USERPROFILE", "C:\\Users\\ann"), ("APPDATA", "C:\\Roaming")]);
        assert_eq!(e.home(), Some(PathBuf::from("C:\\msys\\home\\ann")));
        assert_eq!(e.config_home(), Some(PathBuf::from("C:\\Roaming")));
    }
}
