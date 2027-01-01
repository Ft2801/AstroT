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

//! The per-user directories of the suite, on every system.
//!
//! Unix keeps the layout AstroT has always used: the home directory is `$HOME`, the settings live
//! under `~/.config`, the data under `$XDG_DATA_HOME` or `~/.local/share` and the caches under
//! `$XDG_CACHE_HOME` or `~/.cache`. Windows has no `HOME` on a standard installation, so the home
//! directory is `%USERPROFILE%` and the three locations are the ones of the system: the roaming
//! `%APPDATA%` for the settings and the local `%LOCALAPPDATA%` for the data and the caches.
//!
//! A service, a container or a build may run with a `HOME` that is missing or is no folder, or with
//! `XDG_*` variables that lead nowhere: a folder that cannot exist is not used, the home of the
//! account takes the place of `$HOME`, and the callers fall back to the temporary folder.
//!
//! Every function reads the environment through [`Env`], so the rules are tested on any system
//! without touching the environment of the test process.

use std::path::{Path, PathBuf};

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

/// Whether `dir` is a folder or can become one: its nearest parent that exists is a folder.
fn possible(dir: &Path) -> bool {
    dir.is_absolute() && dir.ancestors().find(|p| p.exists()).is_some_and(Path::is_dir)
}

/// The environment of the process without the folders that cannot exist, with the home of the
/// account where `$HOME` is none.
fn usable_env() -> Env<impl Fn(&str) -> Option<String>> {
    let env = process_env();
    Env {
        var: move |name: &str| {
            let value = (env.var)(name);
            if cfg!(windows) {
                return value;
            }
            match name {
                "HOME" => value
                    .filter(|v| Path::new(v).is_dir())
                    .or_else(|| account_home().filter(|h| h.is_dir()).map(|h| h.to_string_lossy().into_owned())),
                _ if name.starts_with("XDG_") => value.filter(|v| possible(Path::new(v))),
                _ => value,
            }
        },
        windows: env.windows,
    }
}

/// The home directory in the record of the account.
fn account_home() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        // without `HOME` the system looks the account up, wherever it is kept
        if std::env::var_os("HOME").is_none() {
            return std::env::home_dir();
        }
        let uid = rustix::process::getuid().as_raw().to_string();
        let accounts = std::fs::read_to_string("/etc/passwd").ok()?;
        home_of_account(&accounts, &uid)
    }
    #[cfg(not(unix))]
    None
}

/// The home of the user number `uid` in the text of `/etc/passwd`.
#[cfg(any(unix, test))]
fn home_of_account(accounts: &str, uid: &str) -> Option<PathBuf> {
    accounts.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        (fields.len() >= 7 && fields[2] == uid && !fields[5].is_empty()).then(|| PathBuf::from(fields[5]))
    })
}

/// The home directory of the user (see [`Env::home`]).
pub fn home() -> Option<PathBuf> {
    usable_env().home()
}

/// The directory of the settings of the user (see [`Env::config_home`]).
pub fn config_home() -> Option<PathBuf> {
    usable_env().config_home()
}

/// The directory of the data of the user (see [`Env::data_home`]).
pub fn data_home() -> Option<PathBuf> {
    usable_env().data_home()
}

/// The directory of the caches of the user (see [`Env::cache_home`]).
pub fn cache_home() -> Option<PathBuf> {
    usable_env().cache_home()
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
    fn a_folder_that_cannot_exist_is_not_used() {
        let root = std::env::temp_dir().join(format!("astrot dirs {}", std::process::id()));
        std::fs::create_dir_all(&root).expect("folder");
        let file = root.join("file");
        std::fs::write(&file, b"x").expect("file");
        assert!(possible(&root) && possible(&root.join("new/one")));
        assert!(!possible(&file) && !possible(&file.join("cache")), "a file is no folder");
        assert!(!possible(Path::new("relative/cache")));
        std::fs::remove_dir_all(&root).expect("clean");
    }

    #[test]
    fn the_account_gives_the_home_that_is_missing() {
        let accounts = "root:x:0:0:root:/root:/bin/bash\nann:x:1000:1000:Ann:/home/ann:/bin/bash\nbad:1001\n";
        assert_eq!(home_of_account(accounts, "1000"), Some(PathBuf::from("/home/ann")));
        assert_eq!(home_of_account(accounts, "1001"), None);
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
