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

//! The images and the projects opened last, newest first, for the Open and Project menus of
//! the toolbar. They live in `recent.json` beside the settings, apart from them: the Settings
//! window edits a copy of the settings, and its OK must not bring back an older list.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How many entries each list keeps.
pub(crate) const MAX: usize = 10;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Recent {
    pub images: Vec<String>,
    pub projects: Vec<String>,
    /// The menu entries of the tools opened last, and of the favourite ones in the order chosen.
    pub tools: Vec<String>,
    pub favorites: Vec<String>,
    /// The working folder chosen last with the button of the toolbar.
    pub folder: String,
}

impl Recent {
    fn path() -> PathBuf {
        crate::settings::AppSettings::config_path().with_file_name("recent.json")
    }

    /// The lists of the last session; empty when the file is missing or damaged.
    pub(crate) fn load() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        let mut kept: Self = std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        for path in kept.images.iter_mut().chain(&mut kept.projects).chain(std::iter::once(&mut kept.folder)) {
            *path = astrot_core::paths::native_text(path);
        }
        kept
    }

    fn save(&self) {
        if cfg!(test) {
            return;
        }
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = astrot_core::atomic::save(path, text);
        }
    }

    /// `path` goes to the top of `list`, once, and the list keeps its last `MAX` entries.
    fn push(list: &mut Vec<String>, path: &Path) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let text = path.display().to_string();
        let same = |a: &str| if cfg!(windows) { a.eq_ignore_ascii_case(&text) } else { a == text };
        list.retain(|p| !same(p));
        list.insert(0, text);
        list.truncate(MAX);
    }

    pub(crate) fn set_folder(&mut self, path: &Path) {
        self.folder = path.display().to_string();
        self.save();
    }

    pub(crate) fn add_image(&mut self, path: &Path) {
        Self::push(&mut self.images, &astrot_core::paths::native(path));
        self.save();
    }

    pub(crate) fn add_project(&mut self, path: &Path) {
        Self::push(&mut self.projects, &astrot_core::paths::native(path));
        self.save();
    }

    pub(crate) fn forget_project(&mut self, path: &str) {
        self.projects.retain(|p| !std::path::Path::new(p).eq(Path::new(path)));
        self.save();
    }

    pub(crate) fn add_tool(&mut self, path: &str) {
        self.tools.retain(|p| p != path);
        self.tools.insert(0, path.to_string());
        self.tools.truncate(MAX);
        self.save();
    }

    /// Adds the tool to the favourites, or takes it away.
    pub(crate) fn toggle_favorite(&mut self, path: &str) {
        let before = self.favorites.len();
        self.favorites.retain(|p| p != path);
        if self.favorites.len() == before {
            self.favorites.push(path.to_string());
        }
        self.save();
    }

    pub(crate) fn clear_images(&mut self) {
        self.images.clear();
        self.save();
    }

    pub(crate) fn clear_projects(&mut self) {
        self.projects.clear();
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_are_kept_by_use_and_the_favourites_by_choice() {
        let mut r = Recent::default();
        for i in 0..MAX + 2 {
            r.add_tool(&format!("Process/T{i}"));
        }
        r.add_tool("Process/T5");
        assert_eq!((r.tools.len(), r.tools[0].as_str()), (MAX, "Process/T5"));
        r.toggle_favorite("Process/B");
        r.toggle_favorite("Process/A");
        assert_eq!(r.favorites, ["Process/B", "Process/A"]);
        r.toggle_favorite("Process/B");
        assert_eq!(r.favorites, ["Process/A"]);
    }

    #[test]
    fn the_newest_path_comes_first_once_and_the_list_stays_short() {
        let mut list = Vec::new();
        for i in 0..MAX + 3 {
            Recent::push(&mut list, Path::new(&format!("/data/img{i}.fit")));
        }
        Recent::push(&mut list, Path::new("/data/img5.fit"));
        assert_eq!(list.len(), MAX);
        assert!(list[0].ends_with("img5.fit"));
        assert_eq!(list.iter().filter(|p| p.ends_with("img5.fit")).count(), 1);
        assert!(list[1].ends_with(&format!("img{}.fit", MAX + 2)));
    }
}
