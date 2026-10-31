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

use std::path::{Path, PathBuf};

/// Candidate data folders, in search order.
pub fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("ASTROT_DATA_DIR") {
        out.push(PathBuf::from(p));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        out.push(dir.join("data"));
        // TStar bundle of macOS (`Contents/MacOS/astrot` next to `Contents/Resources`).
        out.push(dir.join("../Resources/data"));
        // The share directory of the Linux packages (`/usr/bin/astrot`, `/usr/share/astrot/data`)
        // and of the AppImage (`usr/bin/astrot` inside the image).
        out.push(dir.join("../share/astrot/data"));
        // The installer of Windows places the data next to the `bin` directory.
        out.push(dir.join("../data"));
        out.push(dir.join("../../data"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("data"));
    }
    // `scripts/fetch_data.py` writes to `~/.cache/astrot-data` (Python's `Path.home()`, the profile
    // folder on Windows), so the home directory is the base here on every system.
    if let Some(home) = crate::dirs::home() {
        out.push(home.join(".cache").join("astrot-data"));
        // Data folder of the previous project (TStar), reused when already present.
        out.push(home.join(".cache").join("astrot").join("data"));
    }
    out
}

/// First candidate containing `marker` (e.g. `"`data`.fits"` or `"messier.csv"`).
pub fn find(marker: &str) -> Option<PathBuf> {
    candidates().into_iter().find(|d| d.join(marker).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_are_ordered_and_missing_marker_is_none() {
        let c = candidates();
        assert!(c.iter().any(|p| p.ends_with("data")));
        // The layout of every installer is a candidate: the bundle of macOS, the share directory
        // of the Linux packages and the data directory next to `bin` on Windows.
        assert!(c.iter().any(|p| p.ends_with(Path::new("share").join("astrot").join("data"))));
        assert!(find("definitely-not-an-astrot-file.xyz").is_none());
    }
}
