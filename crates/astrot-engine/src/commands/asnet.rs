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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

//! The local astrometry.net solver of `platesolve -localasnet` (`algos/astrometry_solver.c`,
//! `local_asnet_platesolve`): the stars of the image written as an `.xyls` table, `solve-field`
//! run on it (through the bash of the cygwin `ansvr` installation on Windows), its solution read
//! back from the `.wcs` file it writes.

use std::path::{Path, PathBuf};
use std::process::Command;

use astrot_core::{CardValue, Error, Result};
use astrot_register::psf::PsfStar;

use crate::Engine;

/// What the solver is asked, beyond the stars.
pub(crate) struct AsnetRequest<'a> {
    /// Width and height of the image the stars come from.
    pub rx: usize,
    pub ry: usize,
    /// Pixel scale in arc seconds, unused when blind in resolution.
    pub scale: f64,
    /// Centre of the search, `None` when blind in position.
    pub centre: Option<(f64, f64)>,
    /// Search radius in degrees.
    pub radius: f64,
    /// Order of the SIP distortion (1: none).
    pub order: usize,
    /// The file name of the image, its extension replaced by `.xyls` and `.wcs`.
    pub stem: &'a Path,
}

/// A preference of the engine, or its default.
fn pref<T: std::str::FromStr>(e: &Engine, key: &str, default: T) -> T {
    e.prefs.get(key).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

/// `com.pref.asnet_dir`: the folder of the installation set in the settings, else the one of
/// `ASTROT_ASNET_DIR`.
fn asnet_dir(e: &Engine) -> Option<PathBuf> {
    e.prefs
        .get("core.asnet_dir")
        .cloned()
        .or_else(|| std::env::var("ASTROT_ASNET_DIR").ok())
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

/// A path as one word of a bash script: nothing in a name is run or replaced by the shell.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

/// `get_asnet_shell` (Windows): the cygwin installation, `%LOCALAPPDATA%\cygwin_ansvr` by
/// default.
fn asnet_shell(e: &Engine) -> PathBuf {
    asnet_dir(e).unwrap_or_else(|| {
        let local = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
        local.join("cygwin_ansvr")
    })
}

/// `get_asnet_bin` (other systems): `solve-field` in the configured folder or in the path.
fn asnet_bin(e: &Engine) -> PathBuf {
    if let Some(dir) = asnet_dir(e) {
        return dir.join("solve-field");
    }
    let named = PathBuf::from("solve-field");
    let path = std::env::var_os("PATH").unwrap_or_default();
    if std::env::split_paths(&path).any(|d| d.join(&named).is_file()) {
        return named;
    }
    usual_bins().map(|d| d.join(&named)).find(|p| p.is_file()).unwrap_or(named)
}

/// Where the package managers and the sources of astrometry.net put the programs: an application
/// started from the desktop of macOS has none of them on its path.
fn usual_bins() -> impl Iterator<Item = PathBuf> {
    ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin", "/usr/local/astrometry/bin"].into_iter().map(PathBuf::from)
}

/// The path of the programs `solve-field` starts in turn.
fn with_usual_bins(command: &mut Command) -> &mut Command {
    if cfg!(windows) {
        return command;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    match std::env::join_paths(std::env::split_paths(&path).chain(usual_bins())) {
        Ok(all) => command.env("PATH", all),
        Err(_) => command,
    }
}

/// `get_asnet_version`: the version `solve-field` reports, `<0.88` for the old builds that know
/// no `--version`; `None` when it cannot be run.
pub(crate) fn version(e: &Engine) -> Option<String> {
    let out = if cfg!(windows) {
        astrot_core::children::output(super::proc::no_window(&mut Command::new(asnet_shell(e).join("bin").join("bash"))).args([
            "-l",
            "-c",
            "solve-field --version",
        ]))
    } else {
        astrot_core::children::output(with_usual_bins(&mut Command::new(asnet_bin(e))).arg("--version"))
    }
    .ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        return String::from_utf8_lossy(&out.stderr).contains("unknown option").then(|| "<0.88".to_string());
    }
    let mut lines = stdout.splitn(2, '\n');
    let first = lines.next().unwrap_or("").trim().to_string();
    Some(if lines.next().is_none_or(|rest| rest.trim().is_empty()) { first } else { "<0.88".to_string() })
}

/// `save_list_as_FITS_table`: the stars as the binary table `solve-field` reads, `X`, `Y`,
/// `FLUX`, `BACKGROUND` in single precision, with the astrometry.net convention of pixel centres
/// at 1 and the Y axis upwards.
pub(crate) fn write_xyls(path: &Path, stars: &[PsfStar], rx: usize, ry: usize) -> Result<()> {
    fn card(key: &str, value: &str, comment: &str) -> String {
        let text = if comment.is_empty() { format!("{key:<8}= {value:>20}") } else { format!("{key:<8}= {value:>20} / {comment}") };
        format!("{text:<80.80}")
    }
    fn text(v: &str) -> String {
        format!("{:<20}", format!("'{v:<8}'"))
    }
    fn block(mut header: String, end: bool) -> Vec<u8> {
        if end {
            header.push_str(&format!("{:<80}", "END"));
        }
        while !header.len().is_multiple_of(2880) {
            header.push(' ');
        }
        header.into_bytes()
    }
    let n = stars.len();
    let mut primary = String::new();
    primary.push_str(&card("SIMPLE", "T", "file does conform to FITS standard"));
    primary.push_str(&card("BITPIX", "8", "number of bits per data pixel"));
    primary.push_str(&card("NAXIS", "0", "number of data axes"));
    primary.push_str(&card("EXTEND", "T", "FITS dataset may contain extensions"));
    let mut table = String::new();
    table.push_str(&card("XTENSION", &text("BINTABLE"), "binary table extension"));
    table.push_str(&card("BITPIX", "8", "8-bit bytes"));
    table.push_str(&card("NAXIS", "2", "2-dimensional binary table"));
    table.push_str(&card("NAXIS1", "16", "width of table in bytes"));
    table.push_str(&card("NAXIS2", &n.to_string(), "number of rows in table"));
    table.push_str(&card("PCOUNT", "0", "size of special data area"));
    table.push_str(&card("GCOUNT", "1", "one data group (required keyword)"));
    table.push_str(&card("TFIELDS", "4", "number of fields in each row"));
    for (i, name) in ["X", "Y", "FLUX", "BACKGROUND"].iter().enumerate() {
        table.push_str(&card(&format!("TTYPE{}", i + 1), &text(name), "label for field"));
        table.push_str(&card(&format!("TFORM{}", i + 1), &text("1E"), "data format of field: 4-byte REAL"));
    }
    table.push_str(&card("IMAGEW", &rx.to_string(), "Image width in pixels"));
    table.push_str(&card("IMAGEH", &ry.to_string(), "Image height in pixels"));
    let mut data = Vec::with_capacity(n * 16);
    for s in stars {
        for v in [s.xpos + 0.5, ry as f64 - s.ypos + 0.5, s.a, s.b] {
            data.extend_from_slice(&(v as f32).to_be_bytes());
        }
    }
    while data.len() % 2880 != 0 {
        data.push(0);
    }
    let mut out = block(primary, true);
    out.extend(block(table, true));
    out.extend(data);
    std::fs::write(path, out).map_err(|err| Error::io(path, err))
}

/// `local_asnet_platesolve`: the solution cards of the `.wcs` file `solve-field` wrote, `None`
/// when the field did not solve. The lines of the solver go to `log` when the settings ask for
/// them (`astrometry.show_asnet_output`).
pub(crate) fn solve(
    e: &Engine,
    stars: &[PsfStar],
    req: &AsnetRequest<'_>,
    log: &mut Vec<String>,
) -> Result<Option<Vec<astrot_core::Card>>> {
    let Some(version) = version(e) else {
        return Err(Error::param("platesolve", "solve-field was not found, set its path in the preferences"));
    };
    log.push(format!("Running asnet version {version}"));
    let table = req.stem.with_extension("xyls");
    let table = if table.is_absolute() { table } else { e.cwd.join(table) };
    write_xyls(&table, stars, req.rx, req.ry).map_err(|_| Error::param("platesolve", "Failed to create the input data for solve-field"))?;
    let stop = e.cwd.join("stop");
    let mut args: Vec<String> = Vec::new();
    if cfg!(windows) {
        args.extend(["solve-field", "-C", "\"$c\""].map(String::from));
    } else {
        args.push(asnet_bin(e).to_string_lossy().into_owned());
        args.extend(["-C".to_string(), stop.to_string_lossy().into_owned(), "--temp-axy".to_string()]);
    }
    args.extend(
        ["-p", "-O", "-N", "none", "-R", "none", "-M", "none", "-B", "none", "-U", "none", "-S", "none", "--crpix-center", "-s", "FLUX"]
            .map(String::from),
    );
    let percent: f64 = pref(e, "astrometry.percent_scale_range", 20.0);
    let (low, high) = (format!("{:.3}", req.scale * (1.0 - percent / 100.0)), format!("{:.3}", req.scale * (1.0 + percent / 100.0)));
    if req.scale > 0.0 {
        args.extend(["-u".to_string(), "arcsecperpix".into(), "-L".into(), low.clone(), "-H".into(), high.clone()]);
    }
    let max_seconds: i64 = pref(e, "astrometry.max_seconds_run", 30);
    if max_seconds > 0 {
        args.extend(["-l".to_string(), max_seconds.to_string()]);
    }
    if req.order > 1 {
        args.extend(["-t".to_string(), req.order.to_string()]);
    } else {
        args.push("-T".into());
    }
    let radius = format!("{:.1}", req.radius);
    if let Some((ra, dec)) = req.centre {
        let (ra, dec) = (format!("{ra:.6}"), format!("{dec:.6}"));
        args.extend(["--ra".to_string(), ra.clone(), "--dec".into(), dec.clone(), "--radius".into(), radius.clone()]);
        if req.scale > 0.0 {
            log.push(format!(
                "Astrometry.net solving with a search field at RA: {ra}, Dec: {dec}, within a {radius} degrees radius for scales [{low}, {high}]"
            ));
        } else {
            log.push(format!(
                "Astrometry.net solving with a search field at RA: {ra}, Dec: {dec}, within a {radius} degrees radius, blindly for scale"
            ));
        }
    } else if req.scale > 0.0 {
        log.push(format!("Astrometry.net solving blindly in position for scales [{low}, {high}]"));
    } else {
        log.push("Astrometry.net solving blindly".into());
    }
    let mut command = if cfg!(windows) {
        // the command goes through a bash script in the /tmp folder of the cygwin installation,
        // for the paths with spaces and the different cygwin builds
        args.push("\"$p\"".into());
        let shell = asnet_shell(e);
        let script = shell.join("tmp").join("asnet.sh");
        let body = format!("p={}\nc={}\n{}\n", quoted(&table), quoted(&stop), args.join(" "));
        std::fs::write(&script, body).map_err(|err| Error::io(&script, err))?;
        let mut c = Command::new(shell.join("bin").join("bash"));
        c.args(["-l", "-c", "/tmp/asnet.sh"]);
        c
    } else {
        args.push(table.to_string_lossy().into_owned());
        let mut c = Command::new(&args[0]);
        c.args(&args[1..]);
        c
    };
    let out = astrot_core::children::output(with_usual_bins(super::proc::no_window(&mut command)).current_dir(&e.cwd))
        .map_err(|err| Error::param("platesolve", format!("Spawning solve-field failed: {err}")))?;
    let keep_xyls = e.prefs.get("astrometry.keep_xyls_files").is_some_and(|v| v == "true" || v == "1");
    if !keep_xyls {
        let _ = std::fs::remove_file(&table);
    }
    let show = e.prefs.get("astrometry.show_asnet_output").is_some_and(|v| v == "true" || v == "1");
    let mut success = false;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if show {
            log.push(format!("solve-field: {line}"));
        }
        if line.starts_with("Did not solve") {
            log.push("No astrometric solution found".into());
            break;
        }
        if line.starts_with("Field center: (RA,Dec)") {
            success = true;
        }
    }
    if !success {
        return Ok(None);
    }
    let wcs_file = if req.stem.is_absolute() { req.stem.with_extension("wcs") } else { e.cwd.join(req.stem.with_extension("wcs")) };
    let (meta, _, _) = astrot_fits::read_metadata(&wcs_file).map_err(|_| {
        Error::param("platesolve", format!("Could not read the solution from solve-field (expected in file {})", wcs_file.display()))
    })?;
    let keep_wcs = e.prefs.get("astrometry.keep_wcs_files").is_some_and(|v| v == "true" || v == "1");
    if !keep_wcs {
        let _ = std::fs::remove_file(&wcs_file);
    }
    let keep = |k: &str| {
        matches!(
            k,
            "CTYPE1" | "CTYPE2" | "CUNIT1" | "CUNIT2" | "CRPIX1" | "CRPIX2" | "CRVAL1" | "CRVAL2" | "LONPOLE" | "LATPOLE" | "EQUINOX"
        ) || k.starts_with("CD1_")
            || k.starts_with("CD2_")
            || k.starts_with("A_")
            || k.starts_with("B_")
            || k.starts_with("AP_")
            || k.starts_with("BP_")
    };
    let mut cards: Vec<astrot_core::Card> = meta.cards.into_iter().filter(|c| keep(c.key.trim())).collect();
    // the solver's own mark
    cards.push(astrot_core::Card::new("PLTSOLVD", CardValue::Logical(true), format!("Solved by Astrometry.net ({version})")));
    Ok(Some(cards))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_the_script_is_never_a_command() {
        assert_eq!(quoted(Path::new("C:/M 42/$(rm x)`y`.xyls")), "'C:/M 42/$(rm x)`y`.xyls'");
        assert_eq!(quoted(Path::new("l'orsa")), r"'l'\''orsa'");
    }

    #[test]
    fn the_star_table_is_a_fits_binary_table_of_four_floats() {
        let dir = std::env::temp_dir().join(format!("astrot_xyls_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("stars.xyls");
        let star = |x: f64, y: f64, a: f64| PsfStar {
            profile: astrot_register::psf::Profile::Gaussian,
            b: 0.1,
            a,
            x0: 0.0,
            y0: 0.0,
            beta: -1.0,
            sx: 1.0,
            sy: 1.0,
            fwhmx: 2.0,
            fwhmy: 2.0,
            angle: 0.0,
            mag: 0.0,
            rmse: 0.0,
            xpos: x,
            ypos: y,
            layer: 0,
            sat: 1.0,
            r: 0,
            has_saturated: false,
            fwhmx_arcsec: -1.0,
            fwhmy_arcsec: -1.0,
            ra: 0.0,
            dec: 0.0,
        };
        write_xyls(&path, &[star(10.0, 20.0, 0.5), star(30.0, 5.0, 0.25)], 100, 80).expect("written");
        let bytes = std::fs::read(&path).expect("read");
        assert_eq!(bytes.len(), 3 * 2880, "primary header, table header, one data block");
        let header = String::from_utf8_lossy(&bytes[2880..5760]);
        assert!(header.starts_with("XTENSION= 'BINTABLE'"), "{}", &header[..80]);
        assert!(header.contains("NAXIS2  =                    2"));
        assert!(header.contains("TTYPE3  = 'FLUX    '"));
        let row0: Vec<f32> = (0..4).map(|k| f32::from_be_bytes(bytes[5760 + 4 * k..5764 + 4 * k].try_into().unwrap())).collect();
        assert_eq!(row0, vec![10.5, 60.5, 0.5, 0.1]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
