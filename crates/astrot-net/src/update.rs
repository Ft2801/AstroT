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

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

/// The repository the suite is published from: the single source of every address below, so a
/// fork changes one line instead of four documents that could disagree.
pub const REPOSITORY: &str = "https://github.com/Ft2801/AstroT";
/// The owner and the name of the repository, as the API addresses them (`Ft2801/AstroT`).
pub const REPOSITORY_SLUG: &str = "Ft2801/AstroT";
/// The asset the release publishes with the digest of every package.
pub const CHECKSUMS_ASSET: &str = "SHA256SUMS.txt";

/// The URL of the latest release document of the project.
pub fn latest_release_url() -> String {
    format!("{REPOSITORY}/releases/latest")
}

/// The API document that describes the latest release, derived from the one repository address
/// instead of being written a second time.
pub fn latest_release_api() -> String {
    format!("https://api.github.com/repos/{REPOSITORY_SLUG}/releases/latest")
}

/// The checksum file of the latest release, at the address GitHub forwards to that release. Unlike
/// the API, which answers 60 requests an hour to a whole network, this address has no such limit.
pub fn latest_checksums_url() -> String {
    format!("{REPOSITORY}/releases/latest/download/{CHECKSUMS_ASSET}")
}

/// The release a checksum file describes: it lists every package, and their names hold the version.
pub fn release_of_checksums(text: &str) -> Result<Release, String> {
    let names: Vec<&str> = text
        .lines()
        .filter_map(|line| line.trim().split_once(char::is_whitespace))
        .filter(|(digest, _)| digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|(_, name)| name.trim().trim_start_matches('*'))
        .filter(|name| package_file_name(name).is_ok())
        .collect();
    let version =
        names.iter().find_map(|name| package_version(name)).ok_or_else(|| format!("{CHECKSUMS_ASSET} lists no package of AstroT"))?;
    let tag = format!("v{version}");
    let asset = |name: &str| Asset { name: name.to_string(), size: 0, url: format!("{REPOSITORY}/releases/download/{tag}/{name}") };
    let assets = names.iter().copied().chain([CHECKSUMS_ASSET]).map(asset).collect();
    Ok(Release { name: tag.clone(), notes: String::new(), page: format!("{REPOSITORY}/releases/tag/{tag}"), assets, tag, version })
}

/// A release as its checksum file describes it, with the text of the file: the one of `version`,
/// else the latest.
pub fn release_with_checksums(version: Option<&str>, timeout: Duration) -> Result<(Release, String), String> {
    let url = version.map_or_else(latest_checksums_url, |v| format!("{REPOSITORY}/releases/download/v{v}/{CHECKSUMS_ASSET}"));
    let text = crate::patiently(|| crate::fetch(&url, timeout))?;
    Ok((release_of_checksums(&text)?, text))
}

/// The portable package of this system, which holds the AI components.
pub fn portable_asset(release: &Release) -> Option<&Asset> {
    let arch = if std::env::consts::ARCH == "aarch64" { "arm64" } else { "x86_64" };
    let os = std::env::consts::OS;
    release.assets.iter().find(|a| a.name.ends_with(&format!("-{os}-{arch}-portable.zip")))
}

/// The latest release, with the whole changelog as its notes: from its checksum file, else from
/// the API. A failure that a moment can heal is tried again.
pub fn latest_release(timeout: Duration) -> Result<Release, String> {
    let mut release = crate::patiently(|| {
        crate::fetch(&latest_checksums_url(), timeout)
            .and_then(|text| release_of_checksums(&text))
            .or_else(|err| crate::fetch(&latest_release_api(), timeout).and_then(|json| parse_release(&json)).map_err(|_| err))
    })?;
    if let Some(all) = crate::fetch(&changelog_url(&release.tag), timeout).ok().and_then(|text| changelog_versions(&text)) {
        release.notes = all;
    }
    // The checksum file holds no sizes: the one of the package of this system is asked for.
    if let Some(name) = platform_asset(&release).filter(|a| a.size == 0).map(|a| a.name.clone())
        && let Some(asset) = release.assets.iter_mut().find(|a| a.name == name)
    {
        asset.size = crate::content_length(&asset.url, timeout).unwrap_or(0);
    }
    Ok(release)
}

/// The whole changelog of the project as it stands at a release tag: the update window shows
/// every version, not only the notes of the latest one.
pub fn changelog_url(tag: &str) -> String {
    format!("https://raw.githubusercontent.com/{REPOSITORY_SLUG}/{tag}/CHANGELOG.md")
}

/// The versions of a changelog, from the first `## ` heading on: the title and the preamble of
/// the file are left out.
pub fn changelog_versions(text: &str) -> Option<String> {
    let text = text.replace("\r\n", "\n");
    let start = if text.starts_with("## ") { 0 } else { text.find("\n## ")? + 1 };
    Some(text[start..].trim_end().to_string())
}

/// The page a user opens when the automatic installer is not the right way to update.
pub fn releases_page() -> String {
    format!("{REPOSITORY}/releases")
}

/// One file attached to a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Name of the file, as the release publishes it.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Direct download URL.
    pub url: String,
}

/// A release of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The tag, for example `v1.0.0`.
    pub tag: String,
    /// The version without the leading `v`.
    pub version: String,
    /// The title of the release.
    pub name: String,
    /// The notes, as Markdown.
    pub notes: String,
    /// The page of the release in a browser.
    pub page: String,
    /// The files attached to it.
    pub assets: Vec<Asset>,
}

impl Release {
    /// The asset with this exact name.
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// The checksum file of the release, when it publishes one.
    pub fn checksums(&self) -> Option<&Asset> {
        self.asset(CHECKSUMS_ASSET)
    }
}

/// Parses the `releases/latest` document (or one element of `releases`).
///
/// A document that is not a release (the error object GitHub answers for a repository without
/// releases) is refused with the message GitHub gave, so the window can show it.
pub fn parse_release(json: &str) -> Result<Release, String> {
    let value: Value = serde_json::from_str(json).map_err(|err| format!("the release document is not JSON: {err}"))?;
    if let Some(message) = value.get("message").and_then(Value::as_str) {
        return Err(format!("the release feed answered: {message}"));
    }
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| "the release document has no tag name".to_string())?
        .trim()
        .to_string();
    let version = normalize_version(&tag);
    let name = value.get("name").and_then(Value::as_str).unwrap_or(&tag).to_string();
    let notes = value.get("body").and_then(Value::as_str).unwrap_or("").to_string();
    let page =
        value.get("html_url").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("{REPOSITORY}/releases/tag/{tag}"));
    let mut assets = Vec::new();
    if let Some(list) = value.get("assets").and_then(Value::as_array) {
        for asset in list {
            let Some(name) = asset.get("name").and_then(Value::as_str) else { continue };
            let Some(url) = asset.get("browser_download_url").and_then(Value::as_str) else { continue };
            assets.push(Asset {
                name: name.to_string(),
                size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
                url: url.to_string(),
            });
        }
    }
    Ok(Release { tag, version, name, notes, page, assets })
}

/// `v1.2.3` and `1.2.3` and `1.2.3-beta.1` all describe the same ordering rule; this keeps the
/// number part and the pre-release suffix, dropping the prefix.
pub fn normalize_version(text: &str) -> String {
    let trimmed = text.trim();
    let trimmed = trimmed.strip_prefix('v').or_else(|| trimmed.strip_prefix('V')).unwrap_or(trimmed);
    trimmed.split('+').next().unwrap_or(trimmed).to_string()
}

/// The numeric and pre-release parts of a version.
fn parts(version: &str) -> (Vec<u64>, Option<String>) {
    let version = normalize_version(version);
    let (number, pre) = match version.split_once('-') {
        Some((number, pre)) => (number, Some(pre.to_string())),
        None => (version.as_str(), None),
    };
    let numbers = number.split('.').map(|p| p.trim().parse::<u64>().unwrap_or(0)).collect();
    (numbers, pre)
}

/// True when `candidate` is a later release than `current`.
///
/// A release candidate sorts before its final release (`1.0.0-rc1 < 1.0.0`), the way semantic
/// versioning defines it; two versions with the same number are ordered by that rule and never
/// considered newer when the running build is the final one.
pub fn is_newer(current: &str, candidate: &str) -> bool {
    let (a, pre_a) = parts(current);
    let (b, pre_b) = parts(candidate);
    for i in 0..a.len().max(b.len()) {
        let left = a.get(i).copied().unwrap_or(0);
        let right = b.get(i).copied().unwrap_or(0);
        if left != right {
            return right > left;
        }
    }
    match (pre_a, pre_b) {
        (None, None) => false,
        (None, Some(_)) => false,
        (Some(_), None) => true,
        (Some(x), Some(y)) => compare_prerelease(&x, &y) == std::cmp::Ordering::Less,
    }
}

/// The order semantic versioning gives two pre-release labels: identifier by identifier (split
/// on `.`), numbers by value and before words, words by their ASCII text, a label that runs out
/// first sorts first. The run of digits at the end of a word is compared by value as well, so
/// `rc9 < rc10` and `beta2 < beta11` hold for the labels this project tags.
fn compare_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        let (x, y) = match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => (x, y),
        };
        let order = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(m), Ok(n)) => m.cmp(&n),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => compare_word(x, y),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// `rc10` against `rc9`: the letters, then the trailing number by value.
fn compare_word(x: &str, y: &str) -> std::cmp::Ordering {
    fn split(s: &str) -> (&str, Option<u64>) {
        let digits = s.len() - s.bytes().rev().take_while(u8::is_ascii_digit).count();
        (&s[..digits], s[digits..].parse::<u64>().ok())
    }
    let ((xs, xn), (ys, yn)) = (split(x), split(y));
    xs.cmp(ys).then(xn.cmp(&yn)).then_with(|| x.cmp(y))
}

/// The suffix the packages of this platform carry, most specific first.
fn platform_suffixes() -> Vec<String> {
    if std::env::consts::OS == "linux" {
        return linux_suffixes(std::env::consts::ARCH, linux_install());
    }
    if std::env::consts::OS == "windows" && windows_portable() {
        return windows_portable_suffixes(std::env::consts::ARCH);
    }
    suffixes_for(std::env::consts::OS, std::env::consts::ARCH)
}

/// The marker file at the top of the portable package of Windows, next to `astrot.exe`.
pub const PORTABLE_MARKER: &str = "AstroT.portable";

/// Whether the running AstroT of Windows is the portable package (its marker is next to the
/// executable): an update then brings the portable package, never the MSI.
pub fn windows_portable() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(PORTABLE_MARKER).is_file())).unwrap_or(false)
}

/// The packages of a portable copy of Windows: the portable archive of the architecture (the
/// x86-64 one after it on ARM64, which Windows 11 on ARM runs), then the MSI.
pub fn windows_portable_suffixes(arch: &str) -> Vec<String> {
    let portable = if arch == "aarch64" || arch == "arm64" {
        vec!["windows-arm64-portable.zip".to_string(), "windows-x86_64-portable.zip".into()]
    } else {
        vec!["windows-x86_64-portable.zip".to_string()]
    };
    portable.into_iter().chain(suffixes_for("windows", arch)).collect()
}

/// How AstroT was installed on Linux: an update keeps the same kind of package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxInstall {
    /// The single file of an AppImage (`$APPIMAGE` names it).
    AppImage,
    /// The Debian package, under `/usr`.
    Deb,
    /// An unpacked build outside /usr (a development checkout or a manually copied folder):
    /// no package of the release replaces it, the folder is opened instead.
    Portable,
}

/// The kind of the running installation on Linux.
pub fn linux_install() -> LinuxInstall {
    let appimage = std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty());
    let exe = std::env::current_exe().ok();
    linux_install_of(appimage, exe.as_deref())
}

/// [`linux_install`] from its inputs, testable on any system.
pub fn linux_install_of(appimage: bool, exe: Option<&std::path::Path>) -> LinuxInstall {
    if appimage {
        LinuxInstall::AppImage
    } else if exe.is_some_and(|p| p.starts_with("/usr")) {
        LinuxInstall::Deb
    } else {
        LinuxInstall::Portable
    }
}

/// The packages of Linux for one architecture, the kind of the installation first: an AppImage is
/// replaced by an AppImage, the Debian package by the Debian package. A folder unpacked outside
/// `/usr` has no package of its own, so it falls back to the AppImage first.
pub fn linux_suffixes(arch: &str, install: LinuxInstall) -> Vec<String> {
    let all = suffixes_for("linux", arch);
    let (debs, images): (Vec<String>, Vec<String>) = all.into_iter().partition(|s| s.ends_with(".deb"));
    if install == LinuxInstall::Deb { debs.into_iter().chain(images).collect() } else { images.into_iter().chain(debs).collect() }
}

/// What [`hand_over`] did with a verified package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandOver {
    /// The installer of the package was started (the MSI wizard, the disk image, the package manager).
    Installer,
    /// The running AppImage was replaced by the new one, which was started.
    Replaced(PathBuf),
    /// The folder of the package was opened.
    Folder,
}

/// Hands a downloaded and verified package to the system, the way the reference does it: the
/// MSI of Windows (which removes the installed version before it copies the new one), the disk
/// image of macOS (the new bundle replaces the whole old one), the package manager for a Debian
/// package (it removes the files the new version no longer has). A running AppImage is replaced by
/// the new file, made executable and started. The settings and the downloaded models live in the
/// folders of the user and are never touched. The caller closes AstroT afterwards.
pub fn hand_over(package: &Path) -> Result<HandOver, String> {
    let name = package.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_ascii_lowercase();
    if cfg!(target_os = "windows") {
        if name.ends_with(".msi") {
            // A Windows Installer package is not an executable: `msiexec /i`, with a progress bar
            // only (no wizard to walk through, no final dialog), and AstroT starts again at the end
            // (`AUTOLAUNCH`, a property of the AstroT package). The verbose log of the
            // installation is written next to the package, for a failed update.
            std::process::Command::new("msiexec.exe")
                .arg("/i")
                .arg(package)
                .args(["/passive", "AUTOLAUNCH=1", "/l*v"])
                .arg(package.with_extension("install.log"))
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(HandOver::Installer);
        }
        open_with_system(package.parent().unwrap_or(package))?;
        return Ok(HandOver::Folder);
    }
    if cfg!(target_os = "macos") {
        if name.ends_with(".dmg") {
            open_with_system(package)?;
            return Ok(HandOver::Installer);
        }
        open_with_system(package.parent().unwrap_or(package))?;
        return Ok(HandOver::Folder);
    }
    if name.ends_with(".appimage")
        && let Some(current) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
    {
        let staged = current.with_extension("new");
        std::fs::copy(package, &staged).map_err(|e| {
            let _ = std::fs::remove_file(&staged);
            format!("{}: {e}", staged.display())
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        }
        // The running image stays mounted from its own inode: the rename only swaps the name.
        std::fs::rename(&staged, &current).map_err(|e| format!("{}: {e}", current.display()))?;
        std::process::Command::new(&current).spawn().map_err(|e| e.to_string())?;
        return Ok(HandOver::Replaced(current));
    }
    if name.ends_with(".deb") || name.ends_with(".appimage") {
        open_with_system(package)?;
        return Ok(HandOver::Installer);
    }
    open_with_system(package.parent().unwrap_or(package))?;
    Ok(HandOver::Folder)
}

/// Opens a file or a folder with the handler of the system.
fn open_with_system(target: &Path) -> Result<(), String> {
    let result = if cfg!(target_os = "windows") {
        std::process::Command::new("explorer").arg(target).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(target).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(target).spawn()
    };
    result.map(|_| ()).map_err(|e| format!("{}: {e}", target.display()))
}

/// The name fragments of the package of one system, in order of preference.
///
/// The installers of `packaging/`: the MSI of Windows, the disk image of macOS, the AppImage and
/// the Debian package of Linux. The function takes the system and the architecture as arguments so
/// the choice is testable for all three platforms from any one of them.
pub fn suffixes_for(os: &str, arch: &str) -> Vec<String> {
    let arch = if arch == "aarch64" || arch == "arm64" { "aarch64" } else { "x86_64" };
    if os == "windows" {
        // The MSI of the architecture (`AstroT-<version>-windows-<arch>.msi`, the older
        // `AstroT_Setup_` names after it), else the x86-64 one, which Windows 11 on ARM runs; an
        // x86-64 PC never takes an ARM64 package (`foreign_fragments`).
        let x64 = ["windows-x86_64.msi".to_string(), "AstroT_Setup_".into(), ".msi".into()];
        if arch == "aarch64" { ["windows-arm64.msi".to_string(), "_arm64.msi".into()].into_iter().chain(x64).collect() } else { x64.into() }
    } else if os == "macos" {
        // One disk image per architecture (`macos-arm64.dmg`, `macos-x86_64.dmg`), then a
        // universal one; a disk image of the other architecture is never picked.
        let dmg_arch = if arch == "aarch64" { "arm64" } else { "x86_64" };
        vec![format!("macos-{dmg_arch}.dmg"), "macos-universal.dmg".into()]
    } else {
        // Linux names the architecture in every package: `x86_64.AppImage`, the Debian package
        // `linux-x86_64.deb` (`_amd64.deb` in the older name), so an ARM machine never receives an
        // x86_64 build. The AppImage comes first: `linux_suffixes` moves the Debian ones ahead for
        // a Debian installation.
        let (label, deb) = if arch == "aarch64" { ("arm64", "_arm64.deb") } else { ("x86_64", "_amd64.deb") };
        vec![format!("{arch}.AppImage"), format!("linux-{label}.deb"), deb.into()]
    }
}

/// The package of this platform in a release, when the release has one.
///
/// The checksum file is never a package, and a package of another architecture is never picked:
/// an Intel build on Apple Silicon would run under emulation at best.
pub fn platform_asset(release: &Release) -> Option<&Asset> {
    asset_for(release, &platform_suffixes(), foreign_fragments(std::env::consts::OS, std::env::consts::ARCH))
}

/// The name fragments of the packages of another architecture that share the fragments of this
/// one: the Windows package of ARM64 starts with `AstroT_Setup_` and ends with `.msi` like the
/// x86-64 one.
pub fn foreign_fragments(os: &str, arch: &str) -> &'static [&'static str] {
    if os == "windows" && arch != "aarch64" && arch != "arm64" { &["arm64", "aarch64"] } else { &[] }
}

/// The first asset that matches the fragments in order and carries none of `foreign`.
pub fn asset_for<'a>(release: &'a Release, suffixes: &[String], foreign: &[&str]) -> Option<&'a Asset> {
    for suffix in suffixes {
        let suffix = suffix.to_ascii_lowercase();
        if let Some(asset) = release.assets.iter().find(|a| {
            let name = a.name.to_ascii_lowercase();
            !name.ends_with(".sha256sums.txt")
                && a.name != CHECKSUMS_ASSET
                && name.contains(&suffix)
                && !foreign.iter().any(|f| name.contains(f))
        }) {
            return Some(asset);
        }
    }
    None
}

/// The digest of `file` in the text of a `SHA256SUMS.txt` (`<hex>  <name>` per line).
pub fn expected_sha256(sums: &str, file: &str) -> Option<String> {
    let wanted = file.trim();
    for line in sums.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let digest = fields.next()?;
        let name = fields.next().unwrap_or("").trim_start_matches('*');
        if name.rsplit('/').next().unwrap_or(name) == wanted && digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(digest.to_ascii_lowercase());
        }
    }
    None
}

/// Where a downloaded package is kept: `$ASTROT_UPDATE_DIR`, else `<cache>/astrot/updates`
/// (`$XDG_CACHE_HOME` or `~/.cache` on Unix, `%LOCALAPPDATA%` on Windows), else the temporary
/// directory of the system.
pub fn download_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ASTROT_UPDATE_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    astrot_core::dirs::cache_home().unwrap_or_else(std::env::temp_dir).join("astrot").join("updates")
}

/// The version in the name of a package of AstroT or of the log of its installation; nothing for
/// any other file.
fn package_version(name: &str) -> Option<String> {
    let name = name.to_ascii_lowercase();
    let package = [".msi", ".dmg", ".appimage", ".deb", "-portable.zip", ".install.log"].iter().any(|s| name.ends_with(s));
    let rest = name.strip_prefix("astrot").filter(|_| package)?;
    let rest = rest.strip_prefix("_setup").unwrap_or(rest).strip_prefix(['-', '_'])?;
    let version: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let version = version.trim_end_matches('.');
    // A pre-release label is left alone: `1.3.0-rc1` is not told from `1.3.0-windows`.
    let label = rest[version.len()..].trim_start_matches('-');
    let pre = ["rc", "beta", "alpha"].iter().any(|p| label.starts_with(p));
    (version.contains('.') && !pre).then(|| version.to_string())
}

/// Deletes the packages in `dir` that the running version no longer needs: its own and the older
/// ones, with the logs of their installation. A later version, not installed yet, stays. Returns
/// how many files are still in use and could not be deleted.
pub fn remove_installed(dir: &Path, current: &str) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| e.file_name().to_str().and_then(package_version).is_some_and(|v| !is_newer(current, &v)))
        .filter(|e| std::fs::remove_file(e.path()).is_err())
        .count()
}

/// [`remove_installed`] on the folder of the updates, in the background. The installer starts
/// AstroT before it has let go of its package, so the files in use are tried again for a while.
pub fn clean_after_update(current: &'static str) {
    let _ = std::thread::Builder::new().name("update-cleanup".into()).spawn(move || {
        for _ in 0..30 {
            if remove_installed(&download_dir(), current) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

/// The name a package is saved under: the published name must be a plain file name, since it
/// comes from the network and is joined to a local directory.
pub fn package_file_name(name: &str) -> Result<&str, String> {
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':']) && !name.chars().any(char::is_control);
    if plain { Ok(name) } else { Err(format!("the release names its package {name:?}, which is not a plain file name")) }
}

/// A package on disk whose digest matched the published one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedPackage {
    /// Where the package was written.
    pub path: PathBuf,
    /// Its size in bytes.
    pub bytes: u64,
    /// Its SHA-256, the value of `SHA256SUMS.txt`.
    pub sha256: String,
}

/// Downloads `asset` into `dir` and accepts it only when its SHA-256 is the one the release
/// publishes in `SHA256SUMS.txt`.
///
/// The digest is read first, so a release without a checksum for the package is refused before a
/// byte of the package is fetched; a package that does not match is deleted and never handed to an
/// installer. `progress` receives the bytes written and the announced size.
pub fn download_verified(
    release: &Release,
    asset: &Asset,
    dir: &Path,
    timeout: Duration,
    max_bytes: u64,
    progress: impl FnMut(u64, Option<u64>) + Send + 'static,
) -> Result<VerifiedPackage, String> {
    let name = package_file_name(&asset.name)?;
    let sums = release.checksums().ok_or_else(|| {
        format!("the release publishes no {CHECKSUMS_ASSET}, so {name} cannot be verified; download it from {}", release.page)
    })?;
    let text = crate::fetch(&sums.url, Duration::from_secs(30)).map_err(|err| format!("{CHECKSUMS_ASSET} could not be read: {err}"))?;
    let expected = expected_sha256(&text, name).ok_or_else(|| format!("{CHECKSUMS_ASSET} lists no digest for {name}"))?;
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let path = dir.join(name);
    let bytes = crate::download_to_file(&asset.url, &path, timeout, max_bytes, progress)?;
    match check_package(&path, &expected) {
        Ok(sha256) => Ok(VerifiedPackage { path, bytes, sha256 }),
        Err(err) => {
            let _ = std::fs::remove_file(&path);
            Err(err)
        }
    }
}

/// The digest of the file on disk against the published one.
fn check_package(path: &Path, expected: &str) -> Result<String, String> {
    let got = crate::hash::sha256_file(path).map_err(|err| format!("{}: {err}", path.display()))?;
    if got.eq_ignore_ascii_case(expected) {
        Ok(got)
    } else {
        Err(format!("the package does not match the published checksum ({got} instead of {expected}); it was deleted"))
    }
}

/// How the release compares with the running build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The running build is the latest release.
    UpToDate,
    /// A later release exists.
    Available(Release),
}

/// Decides what a release means for the running version.
pub fn verdict(current: &str, release: Release) -> Verdict {
    if is_newer(current, &release.version) { Verdict::Available(release) } else { Verdict::UpToDate }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    const DOC: &str = r###"{
      "tag_name": "v1.2.0",
      "name": "AstroT 1.2.0",
      "body": "## Added\n- the update window",
      "html_url": "https://github.com/Ft2801/AstroT/releases/tag/v1.2.0",
      "assets": [
        {"name": "AstroT_Setup_1.2.0.msi", "size": 41, "browser_download_url": "https://example.invalid/win.msi"},
        {"name": "AstroT_Setup_1.2.0_arm64.msi", "size": 42, "browser_download_url": "https://example.invalid/win-arm64.msi"},
        {"name": "AstroT-1.2.0-macos-arm64.dmg", "size": 43, "browser_download_url": "https://example.invalid/macos-arm64.dmg"},
        {"name": "AstroT-1.2.0-macos-x86_64.dmg", "size": 44, "browser_download_url": "https://example.invalid/macos-x86_64.dmg"},
        {"name": "AstroT-1.2.0-x86_64.AppImage", "size": 45, "browser_download_url": "https://example.invalid/x86_64.AppImage"},
        {"name": "astrot_1.2.0_amd64.deb", "size": 46, "browser_download_url": "https://example.invalid/amd64.deb"},
        {"name": "AstroT-1.2.0-aarch64.AppImage", "size": 47, "browser_download_url": "https://example.invalid/aarch64.AppImage"},
        {"name": "astrot_1.2.0_arm64.deb", "size": 48, "browser_download_url": "https://example.invalid/arm64.deb"},
        {"name": "SHA256SUMS.txt", "size": 300, "browser_download_url": "https://example.invalid/SHA256SUMS.txt"}
      ]
    }"###;

    #[test]
    fn the_release_document_is_read_whole() {
        let release = parse_release(DOC).expect("a release");
        assert_eq!(release.tag, "v1.2.0");
        assert_eq!(release.version, "1.2.0");
        assert_eq!(release.assets.len(), 9);
        assert!(release.notes.contains("update window"));
        assert_eq!(release.checksums().map(|a| a.name.as_str()), Some("SHA256SUMS.txt"));
    }

    #[test]
    fn the_checksum_file_describes_the_release() {
        let digest = "ab".repeat(32);
        let text = format!(
            "{digest}  AstroT-1.4.1-windows-arm64.msi\n{digest}  AstroT-1.4.1-windows-x86_64.msi\n{digest}  ../evil.msi\n{digest} *AstroT-1.4.1-x86_64.AppImage\n"
        );
        let release = release_of_checksums(&text).expect("a release");
        assert_eq!((release.tag.as_str(), release.version.as_str()), ("v1.4.1", "1.4.1"));
        assert_eq!(release.assets.len(), 4, "the packages and the checksum file, without the unsafe name");
        let windows = asset_for(&release, &suffixes_for("windows", "x86_64"), foreign_fragments("windows", "x86_64")).expect("a package");
        assert_eq!(windows.url, format!("{REPOSITORY}/releases/download/v1.4.1/AstroT-1.4.1-windows-x86_64.msi"));
        assert!(release.checksums().is_some());
        assert!(release_of_checksums("<html>Not Found</html>").is_err());
    }

    #[test]
    fn the_error_document_of_an_empty_feed_is_reported() {
        let err = parse_release(r#"{"message": "Not Found"}"#).expect_err("no release");
        assert!(err.contains("Not Found"), "{err}");
        assert!(parse_release("not json").is_err());
    }

    #[test]
    fn version_ordering_follows_semver() {
        assert!(is_newer("1.0.0", "1.0.1"));
        assert!(is_newer("1.0.0", "1.1.0"));
        assert!(is_newer("1.9.9", "2.0.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.2.0", "1.1.9"));
        assert!(is_newer("v1.0.0", "v1.0.1"), "the tag prefix is not part of the number");
        assert!(is_newer("1.0.0-rc1", "1.0.0"), "a final release is later than its candidate");
        assert!(!is_newer("1.0.0", "1.0.0-rc1"));
        assert!(is_newer("1.0.0-rc1", "1.0.0-rc2"));
        assert!(is_newer("1.0", "1.0.1"), "a missing component counts as zero");
    }

    #[test]
    fn pre_release_labels_follow_the_semver_precedence() {
        // The number of a candidate is compared by value, not as text.
        assert!(is_newer("1.0.0-rc9", "1.0.0-rc10"));
        assert!(!is_newer("1.0.0-rc10", "1.0.0-rc9"));
        assert!(is_newer("1.0.0-rc.2", "1.0.0-rc.10"));
        // The example list of the specification, each one before the next.
        let chain = ["alpha", "alpha.1", "alpha.beta", "beta", "beta.2", "beta.11", "rc.1"];
        for pair in chain.windows(2) {
            assert!(is_newer(&format!("1.0.0-{}", pair[0]), &format!("1.0.0-{}", pair[1])), "{} < {}", pair[0], pair[1]);
            assert!(!is_newer(&format!("1.0.0-{}", pair[1]), &format!("1.0.0-{}", pair[0])), "{} > {}", pair[1], pair[0]);
        }
        assert!(!is_newer("1.0.0-beta", "1.0.0-beta"));
    }

    #[test]
    fn every_system_gets_the_package_of_its_own_architecture() {
        let linux_arm = suffixes_for("linux", "aarch64");
        assert!(linux_arm.iter().all(|s| !s.contains("x86_64") && !s.contains("amd64")), "{linux_arm:?}");
        assert!(linux_arm.iter().any(|s| s == "aarch64.AppImage"));
        let linux_x86 = suffixes_for("linux", "x86_64");
        assert!(linux_x86.iter().all(|s| !s.contains("aarch64") && !s.contains("arm64")), "{linux_x86:?}");
        let mac_arm = suffixes_for("macos", "aarch64");
        assert_eq!(mac_arm[0], "macos-arm64.dmg");
        assert!(mac_arm.iter().all(|s| !s.contains("x86_64")), "{mac_arm:?}");
        let mac_intel = suffixes_for("macos", "x86_64");
        assert_eq!(mac_intel[0], "macos-x86_64.dmg");
        assert!(mac_intel.iter().all(|s| !s.contains("arm64") && !s.contains("aarch64")), "{mac_intel:?}");
        let windows = suffixes_for("windows", "x86_64");
        assert!(!windows.iter().any(|s| s.contains(".zip")), "an installed copy is updated with the MSI: {windows:?}");
        assert_eq!(windows_portable_suffixes("x86_64")[0], "windows-x86_64-portable.zip");
        assert_eq!(windows_portable_suffixes("aarch64")[..2], ["windows-arm64-portable.zip", "windows-x86_64-portable.zip"]);
    }

    /// The names the release really publishes (`build_release.py`): every system finds its own
    /// package, of its own architecture.
    #[test]
    fn the_published_package_names_are_found() {
        let asset = |name: &str| Asset { name: name.into(), size: 1, url: String::new() };
        let names = [
            "AstroT-1.0.2-aarch64.AppImage",
            "AstroT-1.0.2-linux-arm64.deb",
            "AstroT-1.0.2-linux-x86_64.deb",
            "AstroT-1.0.2-macos-arm64-portable.zip",
            "AstroT-1.0.2-macos-arm64.dmg",
            "AstroT-1.0.2-macos-x86_64-portable.zip",
            "AstroT-1.0.2-macos-x86_64.dmg",
            "AstroT-1.0.2-windows-arm64-portable.zip",
            "AstroT-1.0.2-windows-arm64.msi",
            "AstroT-1.0.2-windows-x86_64-portable.zip",
            "AstroT-1.0.2-windows-x86_64.msi",
            "AstroT-1.0.2-x86_64.AppImage",
            "SHA256SUMS.txt",
        ];
        let release = Release {
            tag: "v1.0.2".into(),
            version: "1.0.2".into(),
            name: String::new(),
            notes: String::new(),
            page: String::new(),
            assets: names.iter().map(|n| asset(n)).collect(),
        };
        let pick = |os: &str, arch: &str| asset_for(&release, &suffixes_for(os, arch), foreign_fragments(os, arch)).map(|a| a.name.clone());
        assert_eq!(pick("windows", "x86_64").as_deref(), Some("AstroT-1.0.2-windows-x86_64.msi"));
        assert_eq!(pick("windows", "aarch64").as_deref(), Some("AstroT-1.0.2-windows-arm64.msi"));
        assert_eq!(pick("macos", "aarch64").as_deref(), Some("AstroT-1.0.2-macos-arm64.dmg"));
        assert_eq!(pick("macos", "x86_64").as_deref(), Some("AstroT-1.0.2-macos-x86_64.dmg"));
        assert_eq!(pick("linux", "x86_64").as_deref(), Some("AstroT-1.0.2-x86_64.AppImage"));
        assert_eq!(pick("linux", "aarch64").as_deref(), Some("AstroT-1.0.2-aarch64.AppImage"));
        let portable =
            |arch: &str| asset_for(&release, &windows_portable_suffixes(arch), foreign_fragments("windows", arch)).map(|a| a.name.clone());
        assert_eq!(portable("x86_64").as_deref(), Some("AstroT-1.0.2-windows-x86_64-portable.zip"));
        assert_eq!(portable("aarch64").as_deref(), Some("AstroT-1.0.2-windows-arm64-portable.zip"));
        let deb = asset_for(&release, &linux_suffixes("x86_64", LinuxInstall::Deb), &[]).map(|a| a.name.clone());
        assert_eq!(deb.as_deref(), Some("AstroT-1.0.2-linux-x86_64.deb"));
    }

    #[test]
    fn windows_takes_the_msi_of_its_own_architecture() {
        let asset = |name: &str| Asset { name: name.into(), size: 1, url: String::new() };
        let both = Release {
            tag: "v1.2.0".into(),
            version: "1.2.0".into(),
            name: String::new(),
            notes: String::new(),
            page: String::new(),
            assets: vec![asset("AstroT_Setup_1.2.0_arm64.msi"), asset("windows-arm64.SHA256SUMS.txt"), asset("AstroT_Setup_1.2.0.msi")],
        };
        let pick = |release: &Release, arch: &str| {
            asset_for(release, &suffixes_for("windows", arch), foreign_fragments("windows", arch)).map(|a| a.name.clone())
        };
        assert_eq!(pick(&both, "x86_64").as_deref(), Some("AstroT_Setup_1.2.0.msi"));
        assert_eq!(pick(&both, "aarch64").as_deref(), Some("AstroT_Setup_1.2.0_arm64.msi"));
        // a release with the x86-64 packages only: Windows 11 on ARM runs them
        let x64_only = Release { assets: vec![asset("AstroT_Setup_1.2.0.msi")], ..both.clone() };
        assert_eq!(pick(&x64_only, "aarch64").as_deref(), Some("AstroT_Setup_1.2.0.msi"));
        // a release with the ARM64 packages only: never for an x86-64 PC
        let arm_only = Release { assets: vec![asset("AstroT_Setup_1.2.0_arm64.msi")], ..both };
        assert_eq!(pick(&arm_only, "x86_64"), None);
    }

    #[test]
    fn a_linux_installation_is_updated_with_the_same_kind_of_package() {
        use std::path::Path;
        assert_eq!(linux_install_of(true, Some(Path::new("/tmp/.mount_x/usr/bin/astrot"))), LinuxInstall::AppImage);
        assert_eq!(linux_install_of(false, Some(Path::new("/usr/bin/astrot"))), LinuxInstall::Deb);
        assert_eq!(linux_install_of(false, Some(Path::new("/home/u/AstroT/bin/astrot"))), LinuxInstall::Portable);
        assert_eq!(linux_suffixes("x86_64", LinuxInstall::AppImage)[0], "x86_64.AppImage");
        assert_eq!(linux_suffixes("x86_64", LinuxInstall::Deb)[0], "linux-x86_64.deb");
        assert_eq!(linux_suffixes("aarch64", LinuxInstall::Deb)[0], "linux-arm64.deb");
        assert_eq!(linux_suffixes("x86_64", LinuxInstall::Portable)[0], "x86_64.AppImage", "no package of its own");
        for kind in [LinuxInstall::AppImage, LinuxInstall::Deb, LinuxInstall::Portable] {
            assert_eq!(linux_suffixes("x86_64", kind).len(), 3, "every package stays as a fall back");
        }
    }

    #[test]
    fn a_package_name_from_the_network_is_a_plain_file_name() {
        assert_eq!(package_file_name("AstroT_Setup_1.2.0.msi"), Ok("AstroT_Setup_1.2.0.msi"));
        for bad in ["", ".", "..", "../evil.exe", "dir/x.exe", "dir\\x.exe", "C:x.exe", "a\nb"] {
            assert!(package_file_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_release_without_checksums_is_refused_before_the_download() {
        let mut release = parse_release(DOC).expect("a release");
        release.assets.retain(|a| a.name != CHECKSUMS_ASSET);
        let asset = release.assets[0].clone();
        let dir = std::env::temp_dir().join(format!("astrot_update_nosums_{}", std::process::id()));
        let err = download_verified(&release, &asset, &dir, Duration::from_secs(1), 1024, |_, _| {}).expect_err("refused");
        assert!(err.contains("cannot be verified"), "{err}");
        assert!(!dir.join(&asset.name).exists(), "nothing was written");
    }

    #[test]
    fn a_package_is_accepted_only_with_its_own_digest() {
        let dir = std::env::temp_dir().join(format!("astrot_update_check_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let path = dir.join("pkg.bin");
        std::fs::write(&path, b"AstroT").expect("the package");
        let digest = crate::hash::sha256_hex(b"AstroT");
        assert_eq!(check_package(&path, &digest.to_ascii_uppercase()).as_deref(), Ok(digest.as_str()));
        let err = check_package(&path, &"0".repeat(64)).expect_err("a different digest");
        assert!(err.contains("does not match"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_download_directory_is_a_folder_of_the_suite() {
        let dir = download_dir();
        assert!(dir.ends_with(Path::new("astrot").join("updates")) || std::env::var_os("ASTROT_UPDATE_DIR").is_some(), "{}", dir.display());
    }

    #[test]
    fn the_package_of_this_platform_is_chosen_and_never_another_architecture() {
        let release = parse_release(DOC).expect("a release");
        let asset = platform_asset(&release).expect("one package of this platform");
        assert_ne!(asset.name, CHECKSUMS_ASSET);
        if cfg!(target_os = "linux") {
            assert!(asset.name.ends_with(".AppImage") || asset.name.ends_with(".deb"), "{}", asset.name);
            assert!(
                asset.name.contains(if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" })
                    || asset.name.contains(if cfg!(target_arch = "aarch64") { "_arm64" } else { "_amd64" }),
                "{}",
                asset.name
            );
        } else if cfg!(target_os = "macos") {
            assert!(asset.name.contains(if cfg!(target_arch = "aarch64") { "macos-arm64" } else { "macos-x86_64" }), "{}", asset.name);
        } else if cfg!(target_os = "windows") {
            assert!(asset.name.starts_with("AstroT_Setup_") && asset.name.ends_with(".msi"), "{}", asset.name);
        }
        assert!(asset.size > 0);
    }

    #[test]
    fn the_checksum_file_is_read_by_name() {
        let sums = "\
# a comment
3f79bb7b435b05321651daefd374cdc681dc06faa65e374e9d28d8f2d4d6b0f4  AstroT-1.2.0-x86_64.AppImage
0b5b6f6f1ecb1b2a1a4fbd4bd4e5b1e9a7ef0f7d4e9d1a37d0e6b4f8d4f0a1b2 *AstroT_Setup_1.2.0.msi
";
        assert_eq!(
            expected_sha256(sums, "AstroT-1.2.0-x86_64.AppImage").as_deref(),
            Some("3f79bb7b435b05321651daefd374cdc681dc06faa65e374e9d28d8f2d4d6b0f4")
        );
        assert!(expected_sha256(sums, "AstroT_Setup_1.2.0.msi").is_some());
        assert!(expected_sha256(sums, "not-there.AppImage").is_none());
        assert!(expected_sha256("garbage", "x").is_none());
    }

    #[test]
    fn the_verdict_compares_the_running_build_with_the_release() {
        let release = parse_release(DOC).expect("a release");
        assert!(matches!(verdict("1.0.0", release.clone()), Verdict::Available(_)));
        assert_eq!(verdict("1.2.0", release.clone()), Verdict::UpToDate);
        assert_eq!(verdict("1.3.0", release), Verdict::UpToDate);
    }

    #[test]
    fn the_installed_packages_are_deleted_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("astrot-update-clean-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("AstroT-1.0.0-folder.msi")).expect("a folder");
        let gone = [
            "AstroT-1.0.2-windows-x86_64.msi",
            "AstroT-1.2.0-windows-arm64.msi",
            "AstroT-1.2.0-windows-x86_64.install.log",
            "AstroT_Setup_1.1.0.msi",
            "AstroT-1.2.0-macos-arm64.dmg",
            "AstroT-1.2.0-x86_64.AppImage",
            "astrot_1.1.0_amd64.deb",
            "AstroT-1.1.0-windows-x86_64-portable.zip",
        ];
        let kept = [
            "AstroT-1.2.1-windows-x86_64.msi",
            "AstroT-1.10.0-x86_64.AppImage",
            "AstroT-1.2.0-rc1-x86_64.AppImage",
            "notes-1.0.0.msi",
            "AstroT-1.0.0.fit",
            "AstroT.msi",
        ];
        for name in gone.iter().chain(&kept) {
            std::fs::write(dir.join(name), b"x").expect("a file");
        }
        assert_eq!(remove_installed(&dir, "1.2.0"), 0);
        assert!(gone.iter().all(|n| !dir.join(n).exists()));
        assert!(kept.iter().all(|n| dir.join(n).is_file()) && dir.join("AstroT-1.0.0-folder.msi").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(remove_installed(&dir, "1.2.0"), 0, "no folder, nothing to do");
    }

    #[test]
    fn the_urls_point_at_the_project() {
        assert_eq!(changelog_url("v1.0.2"), "https://raw.githubusercontent.com/Ft2801/AstroT/v1.0.2/CHANGELOG.md");
        assert_eq!(
            changelog_versions("# Changelog\r\n\nIntro\n\n## v2\n\n- b\n\n## v1\n- a\n").as_deref(),
            Some("## v2\n\n- b\n\n## v1\n- a")
        );
        assert_eq!(changelog_versions("no versions"), None);
        assert_eq!(latest_release_url(), "https://github.com/Ft2801/AstroT/releases/latest");
        assert!(latest_release_api().ends_with("/repos/Ft2801/AstroT/releases/latest"));
        assert!(releases_page().ends_with("/releases"));
        // One source: the slug and the repository address cannot disagree, and the API address
        // is the one derived from them (a fork that edits REPOSITORY alone is caught here).
        assert_eq!(REPOSITORY, format!("https://github.com/{REPOSITORY_SLUG}"));
        assert_eq!(latest_release_api(), format!("https://api.github.com/repos/{REPOSITORY_SLUG}/releases/latest"));
    }
}
