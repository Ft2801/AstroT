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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! Windows: the icon of the executable (Explorer, Start menu, taskbar, the shortcuts of the
//! installer) and its version information, from `packaging/assets/AstroT.ico`, the icon
//! `packaging/scripts/make_assets.py` renders from the master logo. Other systems carry their
//! icon in the bundle or in the desktop entry, so the script does nothing there.

// A build script talks to Cargo through its standard output.
#![allow(clippy::print_stdout)]

fn main() {
    let icon = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/assets/AstroT.ico");
    println!("cargo:rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The version is the one of the workspace (`[workspace.package] version` in Cargo.toml), the
    // single place it is written: the title bar, the About window and the installers read it too.
    let version = env!("CARGO_PKG_VERSION");
    let mut res = winresource::WindowsResource::new();
    res.set_icon(icon)
        .set("ProductName", "AstroT")
        .set("FileDescription", "AstroT")
        .set("ProductVersion", version)
        .set("FileVersion", version)
        .set("CompanyName", "Fabio Tempera")
        .set("LegalCopyright", &format!("\u{a9} {} Fabio Tempera", build_year()))
        .set("OriginalFilename", "astrot.exe");
    if let Err(err) = res.compile() {
        println!("cargo:warning=the icon of the executable could not be embedded: {err}");
        std::process::exit(1);
    }
}

/// The year of the build, for the copyright line of the version information.
fn build_year() -> i64 {
    let mut days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64 / 86_400).unwrap_or(0);
    let mut year = 1970;
    loop {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let len = if leap { 366 } else { 365 };
        if days < len {
            return year;
        }
        days -= len;
        year += 1;
    }
}
