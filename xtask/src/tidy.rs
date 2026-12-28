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

//! `cargo xtask tidy`: takes the superseded builds out of the build folders. Cargo never does it:
//! every change of a dependency, of a version or of the compiler starts new folders beside the old
//! ones, and the incremental data of each of them stays too. What the next build reads again is
//! kept, so that it is as quick as before.
//!
//! Kept are, for each crate of the repository, the newest build of every kind (checked, compiled,
//! test) and set of features, and every build made since a source or a manifest last changed: the
//! same crate is built again for another selection of packages. The tests whose file is gone are
//! not kept. Of the other crates, the ones these builds refer to. Of the incremental data, the
//! ones written by the builds that are kept.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

struct Unit {
    dir: PathBuf,
    /// Package, target, kind, features and platform: of two units that agree the older is superseded.
    group: (String, String, &'static str, String, String),
    own: bool,
    crate_name: String,
    fingerprint: Option<u64>,
    deps: Vec<u64>,
    from: SystemTime,
    to: SystemTime,
}

#[derive(Default)]
struct Freed {
    folders: usize,
    bytes: u64,
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn bytes(dir: &Path) -> u64 {
    entries(dir)
        .iter()
        .map(|p| match p.symlink_metadata() {
            Ok(m) if m.is_dir() => bytes(p),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// The unit in `dir`; `None` for a folder that a build left without its fingerprint, which Cargo
/// builds again anyway.
fn unit(package: &str, dir: &Path, own: bool) -> Option<Unit> {
    let prints = dir.join("fingerprint");
    let json = entries(&prints).into_iter().find(|p| p.extension().is_some_and(|e| e == "json"))?;
    let value: Value = serde_json::from_str(&std::fs::read_to_string(&json).ok()?).ok()?;
    let target = json.file_stem()?.to_string_lossy().into_owned();
    let hex = std::fs::read_to_string(prints.join(&target)).unwrap_or_default();
    let fingerprint = u64::from_str_radix(hex.trim(), 16).ok().filter(|_| hex.trim().len() == 16).map(u64::swap_bytes);
    let deps = value.get("deps")?.as_array()?.iter().filter_map(|d| d.get(3)?.as_u64()).collect();
    let out = entries(&dir.join("out"));
    let has = |ext: &str| out.iter().any(|p| p.extension().is_some_and(|e| e == ext));
    let kind = if has("rlib") {
        "library"
    } else if out.iter().any(|p| !p.extension().is_some_and(|e| e == "d" || e == "rmeta")) {
        "linked"
    } else {
        "checked"
    };
    let listed = out.iter().find(|p| p.extension().is_some_and(|e| e == "d")).and_then(|p| p.file_stem());
    let crate_name = listed.and_then(|s| s.to_string_lossy().rsplit_once('-').map(|(n, _)| n.to_string())).unwrap_or_default();
    let text = |key: &str| value.get(key).map(Value::to_string).unwrap_or_default();
    let ended = modified(&json)?;
    let started = modified(&prints.join("invoked.timestamp")).unwrap_or(ended);
    Some(Unit {
        dir: dir.to_path_buf(),
        group: (package.to_string(), target, kind, text("features"), text("compile_kind")),
        own,
        crate_name,
        fingerprint,
        deps,
        from: started.min(ended),
        to: started.max(ended),
    })
}

/// The units of a profile folder, and the folders of builds that were never finished.
fn units_in(folder: &Path, own: &HashSet<String>) -> (Vec<Unit>, Vec<PathBuf>) {
    let (mut units, mut unfinished) = (Vec::new(), Vec::new());
    for package in entries(&folder.join("build")).into_iter().filter(|p| p.is_dir()) {
        let package_name = name(&package);
        for dir in entries(&package).into_iter().filter(|p| p.is_dir()) {
            match unit(&package_name, &dir, own.contains(&package_name)) {
                Some(u) => units.push(u),
                None if dir.join("out").is_dir() || dir.join("fingerprint").is_dir() => unfinished.push(dir),
                None => {}
            }
        }
    }
    (units, unfinished)
}

/// The units to keep, as places in `units`.
fn kept(units: &[Unit], changed: SystemTime) -> HashSet<usize> {
    let mut newest: HashMap<&(String, String, &str, String, String), usize> = HashMap::new();
    for (i, u) in units.iter().enumerate().filter(|(_, u)| u.own) {
        let n = newest.entry(&u.group).or_insert(i);
        if units[*n].to < u.to {
            *n = i;
        }
    }
    let by_print: HashMap<u64, usize> = units.iter().enumerate().filter_map(|(i, u)| Some((u.fingerprint?, i))).collect();
    let mut todo: Vec<usize> = newest.into_values().collect();
    todo.extend(units.iter().enumerate().filter(|(_, u)| u.own && u.to >= changed).map(|(i, _)| i));
    let mut keep = HashSet::new();
    while let Some(i) = todo.pop() {
        if keep.insert(i) {
            todo.extend(units[i].deps.iter().filter_map(|d| by_print.get(d)));
        }
    }
    keep
}

const ELSEWHERE: &str = "the builds are not where this Cargo is known to put them: nothing was removed";

fn tidy_folder(folder: &Path, own: &HashSet<String>, tests: &HashSet<String>, changed: SystemTime, look: bool) -> Result<Freed, String> {
    // a build that is running holds one of these
    let mut locks = Vec::new();
    for lock in [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"].map(|l| folder.join(l)) {
        if let Ok(file) = File::options().read(true).write(true).open(&lock) {
            file.try_lock().map_err(|_| "a build is running: try again when it has ended".to_string())?;
            locks.push(file);
        }
    }
    let (mut units, mut gone) = units_in(folder, own);
    if !units.iter().any(|u| u.own) {
        return Err(ELSEWHERE.into());
    }
    for u in &mut units {
        u.own &= u.group.1.strip_prefix("test-integration-test-").is_none_or(|t| tests.contains(t));
    }
    let keep = kept(&units, changed);
    let slack = Duration::from_secs(2);
    for data in entries(&folder.join("incremental")).into_iter().filter(|p| p.is_dir()) {
        let data_name = name(&data);
        let written = modified(&data);
        let of = |u: &Unit| {
            data_name.rsplit_once('-').is_some_and(|(n, _)| n == u.crate_name)
                && written.is_some_and(|w| w + slack >= u.from && w <= u.to + slack)
        };
        if !keep.iter().any(|&i| of(&units[i])) {
            gone.push(data);
        }
    }
    gone.extend(units.iter().enumerate().filter(|(i, _)| !keep.contains(i)).map(|(_, u)| u.dir.clone()));
    let mut freed = Freed::default();
    for dir in gone {
        let size = bytes(&dir);
        if look || std::fs::remove_dir_all(&dir).is_ok() {
            freed.folders += 1;
            freed.bytes += size;
        }
    }
    Ok(freed)
}

/// Leaves in `target` what a cache of the CI is worth: the dependencies that the last build used, in
/// every profile and target. The crates of the repository go too, with the programs and the
/// incremental data: a new checkout has new dates, so Cargo always builds them again.
fn trim(target: &Path, own: &HashSet<String>, manifests: SystemTime) -> Result<Freed, String> {
    let folders: Vec<PathBuf> =
        entries(target).into_iter().flat_map(|p| [entries(&p), vec![p]].concat()).filter(|p| p.join("build").is_dir()).collect();
    let (mut units, mut gone) = (Vec::new(), Vec::new());
    for folder in &folders {
        let (found, unfinished) = units_in(folder, own);
        units.extend(found);
        gone.extend(unfinished);
        gone.extend(["incremental", "examples"].map(|d| folder.join(d)).into_iter().filter(|p| p.is_dir()));
        gone.extend(entries(folder).into_iter().filter(|p| p.is_file() && !name(p).starts_with('.')));
    }
    if !units.iter().any(|u| u.own) {
        return Err(ELSEWHERE.into());
    }
    // the build programs of a target are in the folder of the host: all the folders count together
    let keep = kept(&units, manifests);
    gone.extend(units.iter().enumerate().filter(|(i, u)| u.own || !keep.contains(i)).map(|(_, u)| u.dir.clone()));
    let mut freed = Freed::default();
    for path in gone {
        let (size, removed) = if path.is_dir() {
            (bytes(&path), std::fs::remove_dir_all(&path))
        } else {
            (path.metadata().map_or(0, |m| m.len()), std::fs::remove_file(&path))
        };
        // the program that is running stays, on Windows
        if removed.is_ok() {
            freed.folders += 1;
            freed.bytes += size;
        }
    }
    Ok(freed)
}

/// The names of the crates of the repository, and when a manifest last changed.
fn own_crates(root: &Path) -> (HashSet<String>, SystemTime) {
    let crates: Vec<PathBuf> = entries(&root.join("crates")).into_iter().chain([root.join("xtask")]).collect();
    let files = crates.iter().map(|c| c.join("Cargo.toml")).chain(["Cargo.toml", "Cargo.lock", ".cargo/config.toml"].map(|f| root.join(f)));
    let manifests = files.filter_map(|f| modified(&f)).max().unwrap_or(SystemTime::UNIX_EPOCH);
    (crates.iter().map(|c| name(c)).collect(), manifests)
}

/// The names of the integration tests of the crates, and when a source last changed.
fn sources(root: &Path) -> (HashSet<String>, SystemTime) {
    let (mut tests, mut changed) = (HashSet::new(), SystemTime::UNIX_EPOCH);
    for folder in entries(&root.join("crates")) {
        for path in entries(&folder.join("tests")) {
            tests.extend(path.file_stem().map(|n| n.to_string_lossy().into_owned()));
        }
        let mut todo = vec![folder.join("src"), folder.join("tests")];
        while let Some(dir) = todo.pop() {
            for path in entries(&dir) {
                if path.is_dir() {
                    todo.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    changed = changed.max(modified(&path).unwrap_or(changed));
                }
            }
        }
    }
    (tests, changed)
}

/// Prepares `target` for the cache of a CI job.
pub fn cache(root: &Path) -> Result<String, Vec<String>> {
    let (own, manifests) = own_crates(root);
    let freed = trim(&root.join("target"), &own, manifests).map_err(|e| vec![e])?;
    Ok(format!("{} entries removed from the cache, {:.1} GB", freed.folders, freed.bytes as f64 / 1e9))
}

/// Tidies `target/debug`; `look` only tells what would go.
pub fn tidy(root: &Path, look: bool) -> Result<String, Vec<String>> {
    let folder = root.join("target").join("debug");
    if !folder.is_dir() {
        return Ok("no debug builds".into());
    }
    let (own, manifests) = own_crates(root);
    let (tests, changed) = sources(root);
    let freed = tidy_folder(&folder, &own, &tests, changed.max(manifests), look).map_err(|e| vec![e])?;
    let verb = if look { "to remove" } else { "removed" };
    Ok(format!("{} superseded folders {verb}, {:.1} GB", freed.folders, freed.bytes as f64 / 1e9))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400;

    fn touch(path: &Path, day: u64) {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(day * DAY);
        // a folder is opened for writing with this flag on Windows
        let mut options = File::options();
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::custom_flags(&mut options, 0x0200_0000);
        let file = if path.is_dir() && cfg!(unix) { File::open(path) } else { options.write(true).open(path) };
        file.unwrap().set_modified(time).unwrap();
    }

    /// A unit built on `day` with the fingerprint `print`, and its incremental data.
    fn build(root: &Path, package: &str, hash: &str, day: u64, print: u64, dep: u64) {
        let dir = root.join("build").join(package).join(hash);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::create_dir_all(dir.join("fingerprint")).unwrap();
        std::fs::write(dir.join("out").join(format!("{package}-{hash}.d")), b"").unwrap();
        std::fs::write(dir.join("out").join(format!("lib{package}-{hash}.rlib")), b"x").unwrap();
        std::fs::write(dir.join("fingerprint/lib-x"), format!("{:016x}", print.swap_bytes())).unwrap();
        let json = format!(r#"{{"features":"[]","compile_kind":0,"deps":[[1,"d",false,{dep}]]}}"#);
        std::fs::write(dir.join("fingerprint/lib-x.json"), json).unwrap();
        std::fs::write(dir.join("fingerprint/invoked.timestamp"), b"").unwrap();
        touch(&dir.join("fingerprint/lib-x.json"), day);
        touch(&dir.join("fingerprint/invoked.timestamp"), day);
        let data = root.join("incremental").join(format!("{package}-{hash}i"));
        std::fs::create_dir_all(&data).unwrap();
        touch(&data, day);
    }

    #[test]
    fn a_cache_holds_only_the_dependencies_in_use() {
        let root = std::env::temp_dir().join(format!("astrot cache {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (host, target) = (root.join("dist"), root.join("some-target").join("dist"));
        build(&target, "ours", "now", 20, 1, 101);
        build(&target, "ours", "before", 10, 2, 102);
        // a dependency of the target, a build program of the host, and one nobody uses any longer
        build(&target, "used", "a", 1, 101, 103);
        build(&host, "program", "b", 1, 103, 0);
        build(&host, "gone", "c", 1, 102, 0);
        std::fs::write(target.join("astrot"), b"x").unwrap();
        std::fs::write(target.join(".cargo-lock"), b"").unwrap();
        let own: HashSet<String> = ["ours".to_string()].into();
        trim(&root, &own, SystemTime::UNIX_EPOCH + Duration::from_secs(15 * DAY)).unwrap();
        let left = |p: PathBuf| entries(&p).len();
        assert_eq!((left(target.join("build/ours")), left(host.join("build/gone"))), (0, 0));
        assert_eq!((left(target.join("build/used")), left(host.join("build/program"))), (1, 1));
        assert!(!target.join("astrot").exists() && target.join(".cargo-lock").exists() && !target.join("incremental").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_the_superseded_builds_go() {
        let root = std::env::temp_dir().join(format!("astrot tidy {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        build(&root, "ours", "old", 10, 1, 101);
        build(&root, "ours", "newest", 20, 2, 102);
        build(&root, "still", "alone", 5, 3, 103);
        build(&root, "ours", "selection", 19, 4, 104);
        for (hash, print) in [("a", 101), ("b", 102), ("c", 103), ("d", 104)] {
            build(&root, "other", hash, 1, print, 0);
        }
        let own: HashSet<String> = ["ours", "still"].map(String::from).into();
        let tests: HashSet<String> = ["here".to_string()].into();
        let day = |d: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(d * DAY);
        let left = |sub: &str| {
            let mut v: Vec<String> = entries(&root.join(sub)).iter().map(|p| name(p)).collect();
            v.sort();
            v
        };
        // the manifests changed on day 15: the two builds after it are both in use
        assert_eq!(tidy_folder(&root, &own, &tests, day(15), true).unwrap().folders, 3);
        assert_eq!(left("build/ours").len(), 3);
        assert_eq!(tidy_folder(&root, &own, &tests, day(15), false).unwrap().folders, 3);
        assert_eq!((left("build/ours"), left("build/still")), (vec!["newest".into(), "selection".into()], vec!["alone".into()]));
        assert_eq!(left("build/other"), ["b", "c", "d"]);
        assert!(!left("incremental").contains(&"ours-oldi".to_string()));
        assert_eq!(tidy_folder(&root, &own, &tests, day(15), false).unwrap().folders, 0);
        assert_eq!(tidy_folder(&root, &own, &tests, day(30), false).unwrap().folders, 3);
        assert_eq!((left("build/ours"), left("build/other")), (vec!["newest".to_string()], vec!["b".to_string(), "c".to_string()]));
        // the test whose file is gone goes with its data, the other one stays
        for (test, day) in [("here", 6), ("gone", 7)] {
            build(&root, "still", test, day, 50 + day, 0);
            for (from, to) in [("lib-x", ""), ("lib-x.json", ".json")] {
                let prints = root.join("build/still").join(test).join("fingerprint");
                std::fs::rename(prints.join(from), prints.join(format!("test-integration-test-{test}{to}"))).unwrap();
            }
        }
        assert_eq!(tidy_folder(&root, &own, &tests, day(30), false).unwrap().folders, 2);
        assert_eq!(left("build/still"), ["alone", "here"]);
        // another layout is left alone
        std::fs::remove_dir_all(root.join("build")).unwrap();
        assert!(tidy_folder(&root, &own, &tests, day(30), false).is_err());
        assert!(!left("incremental").is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
