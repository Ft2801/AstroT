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

use std::path::{Path, PathBuf};

use astrot_core::{CardValue, Error, Image, Result};
use serde_json::{Value, json};

use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

/// `SPCC_RED`, `SPCC_GREEN`, `SPCC_BLUE`, `SPCC_CLEAR` and `SPCC_INVIS` of `src/algos/spcc.h`.
pub const CHANNEL_RED: u8 = 1;
pub const CHANNEL_GREEN: u8 = 2;
pub const CHANNEL_BLUE: u8 = 4;
const CHANNEL_CLEAR: u8 = CHANNEL_RED | CHANNEL_GREEN | CHANNEL_BLUE;
const CHANNEL_INVIS: u8 = 8;

/// The kind of a database object, one per `type` of the JSON schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    MonoSensor,
    OscSensor,
    MonoFilter,
    OscFilter,
    OscLpf,
    WhiteReference,
}

/// One spectral curve, wavelengths in nanometres and values normalised to the range of the file.
#[derive(Clone, Debug, Default)]
pub struct Curve {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// One entry of the database, the `spcc_object` of the engine.
#[derive(Clone, Debug)]
pub struct SpccObject {
    pub name: String,
    pub model: String,
    pub kind: Kind,
    /// Bit mask of the channels a filter applies to (`SPCC_RED`, `SPCC_GREEN`, `SPCC_BLUE`).
    pub channel: u8,
    pub is_dslr: bool,
    pub curve: Curve,
}

/// The three channels of an OSC sensor, the `osc_sensor` of the engine.
#[derive(Clone, Debug)]
pub struct OscSensor {
    pub model: String,
    pub channels: [Option<SpccObject>; 3],
    pub is_dslr: bool,
}

impl OscSensor {
    /// The model of the sensor, as the database spells it.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// The curve of one channel, `None` when the database lacks it.
    pub fn channel(&self, index: usize) -> Option<&SpccObject> {
        self.channels.get(index).and_then(Option::as_ref)
    }
}

/// The whole database, the `com.spcc_data` of the engine.
#[derive(Clone, Debug, Default)]
pub struct SpccDatabase {
    pub osc_sensors: Vec<OscSensor>,
    pub mono_sensors: Vec<SpccObject>,
    pub mono_filters: [Vec<SpccObject>; 3],
    pub osc_filters: Vec<SpccObject>,
    pub osc_lpf: Vec<SpccObject>,
    pub white_references: Vec<SpccObject>,
}

impl SpccDatabase {
    /// The list a `spcc_list` argument names, by prefix as the reference matches it.
    pub fn list(&self, name: &str) -> Option<(&'static str, Vec<String>)> {
        let entries = |objects: &[SpccObject]| crate::parx::map_collect(objects, |o| o.name.clone());
        if name.starts_with("oscsensor") {
            let models = crate::parx::map_collect(&self.osc_sensors[..], |s| s.model.clone());
            return Some(("OSC Sensors", models));
        }
        if name.starts_with("monosensor") {
            return Some(("Mono Sensors", entries(&self.mono_sensors)));
        }
        if name.starts_with("redfilter") {
            return Some(("Red Filters", entries(&self.mono_filters[0])));
        }
        if name.starts_with("greenfilter") {
            return Some(("Green Filters", entries(&self.mono_filters[1])));
        }
        if name.starts_with("bluefilter") {
            return Some(("Blue Filters", entries(&self.mono_filters[2])));
        }
        if name.starts_with("oscfilter") {
            return Some(("OSC Filters", entries(&self.osc_filters)));
        }
        if name.starts_with("osclpf") {
            return Some(("OSC Low-Pass Filters", entries(&self.osc_lpf)));
        }
        if name.starts_with("whiteref") {
            return Some(("White References", entries(&self.white_references)));
        }
        None
    }
}

/// The folder of the database: `spcc-database`, the destination `data.lock` gives it.
pub fn database_dir() -> Result<PathBuf> {
    let marker = "spcc-database";
    if let Some(folder) = astrot_core::datadir::find(marker) {
        return Ok(folder.join(marker));
    }
    Err(Error::IoBare(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "the SPCC database is not installed; fetch the runtime data first (see data.lock)",
    )))
}

/// Every `.json` file below `dir`, recursively, skipping the schema and the `.git` folder.
fn json_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let reader = std::fs::read_dir(dir).map_err(Error::IoBare)?;
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in reader {
        entries.push(entry.map_err(Error::IoBare)?.path());
    }
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if path.is_dir() {
            if name != ".git" {
                json_files(&path, out)?;
            }
        } else if name.ends_with(".json") && !name.contains("schema") {
            out.push(path);
        }
    }
    Ok(())
}

/// The scale that turns a wavelength of the file into nanometres, as `load_spcc_object_arrays`
/// reads the `units` field.
fn wavelength_scale(units: &str) -> Option<f64> {
    match units {
        "nm" => Some(1.0),
        "micrometer" => Some(1000.0),
        "angstrom" => Some(0.1),
        "m" => Some(1.0e9),
        _ => None,
    }
}

/// The channel mask of a `channel` string; an unknown string is `SPCC_INVIS`, which no filter
/// list accepts, as in `load_spcc_object_from_file`.
fn channel_mask(channel: &str) -> u8 {
    match channel {
        "RED" => CHANNEL_RED,
        "GREEN" => CHANNEL_GREEN,
        "BLUE" => CHANNEL_BLUE,
        "RED GREEN" | "GREEN RED" => CHANNEL_RED | CHANNEL_GREEN,
        "GREEN BLUE" | "BLUE GREEN" => CHANNEL_GREEN | CHANNEL_BLUE,
        "RED BLUE" | "BLUE RED" => CHANNEL_RED | CHANNEL_BLUE,
        "ALL" | "RED GREEN BLUE" | "BLUE GREEN RED" => CHANNEL_CLEAR,
        _ => CHANNEL_INVIS,
    }
}

fn number(value: &Value, field: &str) -> Option<f64> {
    value.get(field)?.as_f64().filter(|v| v.is_finite())
}

fn array<'a>(value: &'a Value, object: &str, field: &str) -> Option<&'a Vec<Value>> {
    value.get(object)?.get(field)?.as_array()
}

/// The curve of one object: `(wavelength * scale, value / range)`, sorted by wavelength with the
/// first of a run of equal wavelengths kept (`remove_duplicate_x`), and for a white reference
/// weighted by wavelength and normalised at the first sample at or above 550 nm.
fn curve_of(object: &Value, kind: Kind) -> Option<Curve> {
    let units = object.get("wavelength")?.get("units")?.as_str()?;
    let scale = wavelength_scale(units)?;
    let range = number(object.get("values")?, "range")?;
    if range == 0.0 {
        return None;
    }
    let wavelengths = array(object, "wavelength", "value")?;
    let values = array(object, "values", "value")?;
    if wavelengths.len() != values.len() || !(5..=2000).contains(&wavelengths.len()) {
        return None;
    }
    let mut pairs: Vec<(f64, f64)> = Vec::with_capacity(wavelengths.len());
    for (w, v) in wavelengths.iter().zip(values) {
        pairs.push((w.as_f64()? * scale, v.as_f64()? / range));
    }
    crate::parx::sort_stable(&mut pairs[..], |a, b| crate::parx::cmp_nan_last(a.0, b.0));
    pairs.dedup_by(|later, first| later.0 == first.0);
    let mut curve = Curve { x: crate::parx::map_collect(&pairs[..], |p| p.0), y: crate::parx::map_collect(&pairs[..], |p| p.1) };
    if kind == Kind::WhiteReference {
        let index = curve.x.iter().position(|&x| x >= 550.0).unwrap_or(curve.x.len().saturating_sub(1));
        let norm = curve.y[index];
        if norm != 0.0 {
            for (x, y) in curve.x.iter().zip(curve.y.iter_mut()) {
                *y = (*y * *x) / norm;
            }
        }
    }
    Some(curve)
}

/// One object of a file, or `None` when a required field is missing or the curves are invalid.
fn object_of(file: &Path, value: &Value, index: usize) -> Option<SpccObject> {
    let kind = match value.get("type")?.as_str()? {
        "MONO_SENSOR" => Kind::MonoSensor,
        "OSC_SENSOR" => Kind::OscSensor,
        "MONO_FILTER" => Kind::MonoFilter,
        "OSC_FILTER" => Kind::OscFilter,
        "OSC_LPF" => Kind::OscLpf,
        "WB_REF" => Kind::WhiteReference,
        _ => return None,
    };
    let text = |field: &str| value.get(field)?.as_str().map(str::to_owned);
    let name = text("name")?;
    let model = text("model")?;
    let _manufacturer = text("manufacturer")?;
    let _source = text("dataSource")?;
    let quality = value.get("dataQualityMarker")?.as_i64()?;
    let version = value.get("version")?.as_i64()?;
    if quality == 0 || version == 0 {
        return None;
    }
    let _ = (file, index);
    let channel = value.get("channel").and_then(Value::as_str).map(channel_mask).unwrap_or(0);
    let is_dslr = value.get("is_dslr").and_then(Value::as_bool).unwrap_or(false);
    let curve = curve_of(value, kind)?;
    Some(SpccObject { name, model, kind, channel, is_dslr, curve })
}

/// One OSC sensor of a file: its first object must be an OSC sensor, and the three channels are
/// read at indexes 0, 1 and 2 and put in red, green, blue order.
fn osc_sensor_of(file: &Path, values: &[Value]) -> Option<OscSensor> {
    if values.len() < 3 {
        return None;
    }
    let mut channels: Vec<SpccObject> = Vec::with_capacity(3);
    for (index, value) in values.iter().take(3).enumerate() {
        let object = object_of(file, value, index)?;
        if object.kind != Kind::OscSensor {
            return None;
        }
        channels.push(object);
    }
    channels.sort_by_key(|c| c.channel);
    let is_dslr = channels.iter().any(|c| c.is_dslr);
    for channel in &mut channels {
        channel.is_dslr = is_dslr;
    }
    let model = channels.first()?.model.clone();
    let mut out: [Option<SpccObject>; 3] = [None, None, None];
    for (slot, channel) in out.iter_mut().zip(channels) {
        *slot = Some(channel);
    }
    Some(OscSensor { model, channels: out, is_dslr })
}

/// Load the whole database from `dir`, as `load_all_spcc_metadata` does.
pub fn load_database(dir: &Path) -> Result<SpccDatabase> {
    let mut files = Vec::new();
    json_files(dir, &mut files)?;
    let mut database = SpccDatabase::default();
    for file in files {
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let root: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let Some(values) = root.as_array() else {
            continue;
        };
        if values.is_empty() {
            continue;
        }
        let first_type = values[0].get("type").and_then(Value::as_str).unwrap_or_default();
        if first_type == "OSC_SENSOR" {
            if let Some(sensor) = osc_sensor_of(&file, values) {
                database.osc_sensors.push(sensor);
            }
            continue;
        }
        for (index, value) in values.iter().enumerate() {
            let Some(object) = object_of(&file, value, index) else {
                continue;
            };
            match object.kind {
                Kind::MonoSensor => database.mono_sensors.push(object),
                Kind::MonoFilter => {
                    for channel in 0..3 {
                        if object.channel & (1 << channel) != 0 {
                            database.mono_filters[channel].push(object.clone());
                        }
                    }
                }
                Kind::OscFilter => database.osc_filters.push(object),
                Kind::OscLpf => database.osc_lpf.push(object),
                Kind::WhiteReference => database.white_references.push(object),
                Kind::OscSensor => {}
            }
        }
    }
    crate::parx::sort_stable(&mut database.osc_sensors[..], |a, b| a.model.cmp(&b.model));
    crate::parx::sort_stable(&mut database.mono_sensors[..], |a, b| a.name.cmp(&b.name));
    crate::parx::sort_stable(&mut database.osc_filters[..], |a, b| a.name.cmp(&b.name));
    crate::parx::sort_stable(&mut database.osc_lpf[..], |a, b| a.name.cmp(&b.name));
    crate::parx::sort_stable(&mut database.white_references[..], |a, b| a.name.cmp(&b.name));
    for list in &mut database.mono_filters {
        crate::parx::sort_stable(&mut list[..], |a, b| a.name.cmp(&b.name));
    }
    Ok(database)
}

/// The names of the database the SPCC dialog lists, and where the database was read from.
#[derive(Clone, Debug, Default)]
pub struct SpccLists {
    pub dir: PathBuf,
    pub white_references: Vec<String>,
    pub osc_sensors: Vec<String>,
    pub mono_sensors: Vec<String>,
    /// The mono filters of the red, green and blue channel.
    pub mono_filters: [Vec<String>; 3],
    pub osc_filters: Vec<String>,
    pub osc_lpf: Vec<String>,
}

/// The lists of the installed SPCC database (`spcc_list` for every list at once).
pub fn spcc_lists() -> Result<SpccLists> {
    let dir = database_dir()?;
    let database = load_database(&dir)?;
    let names = |objects: &[SpccObject]| crate::parx::map_collect(objects, |o| o.name.clone());
    Ok(SpccLists {
        white_references: names(&database.white_references),
        osc_sensors: crate::parx::map_collect(&database.osc_sensors[..], |s| s.model.clone()),
        mono_sensors: names(&database.mono_sensors),
        mono_filters: [names(&database.mono_filters[0]), names(&database.mono_filters[1]), names(&database.mono_filters[2])],
        osc_filters: names(&database.osc_filters),
        osc_lpf: names(&database.osc_lpf),
        dir,
    })
}

/// `spcc_list <oscsensor|monosensor|redfilter|greenfilter|bluefilter|oscfilter|osclpf|whiteref>`
fn parse_spcc_list(args: &[String]) -> Result<Value> {
    let name = args.first().ok_or_else(|| Error::param("arguments", "spcc_list needs the name of a list, aborting."))?;
    if args.len() > 1 {
        return Err(Error::param("arguments", format!("Unexpected argument {}, aborting.", args[1])));
    }
    Ok(serde_json::json!({ "list": name }))
}

fn exec_spcc_list(_e: &mut Engine, p: &Value) -> Result<Outcome> {
    let name = p.get("list").and_then(Value::as_str).unwrap_or_default();
    let database = load_database(&database_dir()?)?;
    let (title, entries) = database.list(name).ok_or_else(|| Error::param("spcc_list", "Unknown SPCC list, aborting."))?;
    let mut out = Outcome::default();
    out.messages.push(title.to_string());
    out.messages.extend(entries);
    Ok(out)
}

/// Role of a curve displayed by the SPCC Spectral Viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpccCurveRole {
    WhiteRef,
    Red,
    Green,
    Blue,
    SensorMono,
    FilterLp,
    FilterCut,
}

/// One curve prepared for plotting in the SPCC Spectral Viewer.
#[derive(Clone, Debug, PartialEq)]
pub struct SpccPlotCurve {
    pub label: String,
    pub role: SpccCurveRole,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// Equipment and white-reference names passed from the SPCC dialog to the Spectral Viewer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpccViewerQuery {
    pub white_ref: String,
    pub mono_sensor: String,
    pub osc_sensor: String,
    pub r_filter: String,
    pub g_filter: String,
    pub b_filter: String,
    pub osc_filter: String,
    pub osc_lpf: String,
    pub narrowband: bool,
}

fn push_curve(out: &mut Vec<SpccPlotCurve>, label: String, role: SpccCurveRole, curve: &Curve, normalize: bool) {
    if curve.x.is_empty() || curve.x.len() != curve.y.len() {
        return;
    }
    let y = if normalize {
        let peak = curve.y.iter().copied().filter(|v| v.is_finite()).fold(0.0_f64, f64::max);
        if peak > 0.0 { curve.y.iter().map(|v| v / peak).collect() } else { curve.y.clone() }
    } else {
        curve.y.clone()
    };
    out.push(SpccPlotCurve { label, role, x: curve.x.clone(), y });
}

/// Collect the spectral curves of the selected white reference, sensor(s), and filters from `database`.
pub fn curves_for_database(database: &SpccDatabase, query: &SpccViewerQuery) -> Vec<SpccPlotCurve> {
    let mut out = Vec::new();
    let white = if query.white_ref.trim().is_empty() { "Average Spiral Galaxy" } else { query.white_ref.trim() };
    if let Some(i) = find_object(&database.white_references, white) {
        let obj = &database.white_references[i];
        push_curve(&mut out, format!("{} (SED, norm)", obj.name), SpccCurveRole::WhiteRef, &obj.curve, true);
    }
    let mono = query.mono_sensor.trim();
    if !mono.is_empty()
        && let Some(i) = find_object(&database.mono_sensors, mono)
    {
        let obj = &database.mono_sensors[i];
        push_curve(&mut out, format!("{} (QE)", obj.name), SpccCurveRole::SensorMono, &obj.curve, false);
    }
    let osc = query.osc_sensor.trim();
    if !osc.is_empty()
        && let Some(i) = find_osc(&database.osc_sensors, osc)
    {
        let sensor = &database.osc_sensors[i];
        let roles = [(0usize, "R", SpccCurveRole::Red), (1usize, "G", SpccCurveRole::Green), (2usize, "B", SpccCurveRole::Blue)];
        for (ch, suffix, role) in roles {
            if let Some(obj) = sensor.channel(ch) {
                push_curve(&mut out, format!("{} ({suffix})", sensor.model), role, &obj.curve, false);
            }
        }
    }
    if !query.narrowband {
        let filters = [
            (0usize, query.r_filter.trim(), "R Filter", SpccCurveRole::Red),
            (1usize, query.g_filter.trim(), "G Filter", SpccCurveRole::Green),
            (2usize, query.b_filter.trim(), "B Filter", SpccCurveRole::Blue),
        ];
        for (ch, name, kind_label, role) in filters {
            if !name.is_empty()
                && let Some(i) = find_object(&database.mono_filters[ch], name)
            {
                let obj = &database.mono_filters[ch][i];
                push_curve(&mut out, format!("{} ({kind_label})", obj.name), role, &obj.curve, false);
            }
        }
        let osc_f = query.osc_filter.trim();
        if !osc_f.is_empty()
            && let Some(i) = find_object(&database.osc_filters, osc_f)
        {
            let obj = &database.osc_filters[i];
            push_curve(&mut out, format!("{} (LP / Cut 1)", obj.name), SpccCurveRole::FilterLp, &obj.curve, false);
        }
    }
    let lpf = query.osc_lpf.trim();
    if !lpf.is_empty()
        && let Some(i) = find_object(&database.osc_lpf, lpf)
    {
        let obj = &database.osc_lpf[i];
        push_curve(&mut out, format!("{} (LP / Cut 2)", obj.name), SpccCurveRole::FilterCut, &obj.curve, false);
    }
    out
}

/// Load the SPCC database and return the curves matching the user's current dialog selections.
pub fn spcc_selection_curves(query: &SpccViewerQuery) -> Result<Vec<SpccPlotCurve>> {
    let database = load_database(&database_dir()?)?;
    Ok(curves_for_database(&database, query))
}

/// `-limitmag=`: an absolute magnitude or an offset, as the leading sign selects in the reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LimitMag {
    /// A plain number: the faintest magnitude to keep.
    Absolute(f64),
    /// A signed number: the offset applied to the automatic limit.
    Offset(f64),
}

/// The `spcc` catalogue the reference can read. Both need Gaia XP spectra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpccCatalog {
    /// The remote Gaia catalogue.
    Gaia,
    /// A local copy of the Gaia catalogue.
    LocalGaia,
}

/// The options of `spcc`, in the order and with the defaults of `do_pcc` (`src/core/command.c`).
#[derive(Clone, Debug)]
pub struct SpccArgs {
    pub mono_sensor: Option<String>,
    pub osc_sensor: Option<String>,
    pub r_filter: Option<String>,
    pub g_filter: Option<String>,
    pub b_filter: Option<String>,
    pub osc_filter: Option<String>,
    pub osc_lpf: Option<String>,
    pub white_ref: Option<String>,
    pub narrowband: bool,
    pub nb_center: [Option<f64>; 3],
    pub nb_bandwidth: [Option<f64>; 3],
    /// `(t0, t1)` with `t0` already negative, as the reference stores it.
    pub bgtol: (f64, f64),
    pub limit_mag: Option<LimitMag>,
    pub catalog: SpccCatalog,
    pub atmos: bool,
    pub obs_height: f64,
    pub pressure_hpa: f64,
    pub pressure_is_slp: bool,
    /// Background model removed before the stars are measured (`-bgmethod=`).
    pub bg_method: super::spcc_options::BgMethod,
    /// Fit the full 3 x 3 colour matrix instead of the three factors (`-matrix`).
    pub matrix: bool,
    /// Degree of the chromatic gradient surface removed after the calibration (`-gradient=`).
    pub gradient: Option<u8>,
    /// Calibrate even when the plate solution does not fit the stars (`-nocheck`).
    pub nocheck: bool,
}

impl Default for SpccArgs {
    fn default() -> Self {
        SpccArgs {
            mono_sensor: None,
            osc_sensor: None,
            r_filter: None,
            g_filter: None,
            b_filter: None,
            osc_filter: None,
            osc_lpf: None,
            white_ref: None,
            narrowband: false,
            nb_center: [None; 3],
            nb_bandwidth: [None; 3],
            bgtol: (-2.8, 2.0),
            limit_mag: None,
            catalog: SpccCatalog::Gaia,
            atmos: false,
            obs_height: 10.0,
            pressure_hpa: 1013.25,
            pressure_is_slp: true,
            bg_method: super::spcc_options::BgMethod::None,
            matrix: false,
            gradient: None,
            nocheck: false,
        }
    }
}

/// The selected objects of the database, resolved by exact name as `get_favourite_spccobject` and
/// `get_favourite_oscsensor` do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// A mono sensor and one filter per channel.
    Mono { sensor: String, filters: [String; 3] },
    /// An OSC sensor, its filter and, for a DSLR, the low pass filter.
    Osc { sensor: String, filter: String, lpf: Option<String> },
}

impl Selection {
    /// The line the reference logs before starting the calibration, wording included.
    pub fn message(&self) -> String {
        match self {
            // The reference format string has no closing quote after the last filter; the
            // wording and the typo are reproduced on purpose.
            Selection::Mono { sensor, filters } => {
                format!("SPCC will use mono senor \"{sensor}\" and filters \"{}\", \"{}\" and \"{}\"", filters[0], filters[1], filters[2])
                    .trim_end_matches('"')
                    .to_string()
            }
            Selection::Osc { sensor, filter, lpf: Some(lpf) } => {
                format!("SPCC will use OSC sensor \"{sensor}\", filter \"{filter}\" and DSLR LPF \"{lpf}\"")
            }
            Selection::Osc { sensor, filter, lpf: None } => {
                format!("SPCC will use OSC sensor \"{sensor}\" and filter \"{filter}\"")
            }
        }
    }
}

fn number_arg(value: &str, arg: &str, name: &str) -> Result<f64> {
    value.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| Error::param(name, format!("Invalid argument to {arg}, aborting.")))
}

/// `spcc` with the options of `do_pcc`: the reference aborts on any unknown argument.
fn parse_spcc(args: &[String]) -> Result<Value> {
    let mut p = SpccArgs::default();
    for arg in args {
        if let Some(v) = arg.strip_prefix("-bgtol=") {
            let (a, b) = v.split_once(',').ok_or_else(|| Error::param("spcc", format!("Invalid argument to {arg}, aborting.")))?;
            let t0 = number_arg(a, arg, "spcc")?;
            let t1 = number_arg(b, arg, "spcc")?;
            if !(0.1..=10.0).contains(&t0) || !(0.1..=10.0).contains(&t1) {
                return Err(Error::param("spcc", format!("Invalid argument to {arg}, aborting.")));
            }
            p.bgtol = (-t0, t1);
        } else if let Some(v) = arg.strip_prefix("-limitmag=") {
            let value = number_arg(v, arg, "spcc")?;
            p.limit_mag = Some(if v.starts_with('-') || v.starts_with('+') { LimitMag::Offset(value) } else { LimitMag::Absolute(value) });
        } else if let Some(v) = arg.strip_prefix("-catalog=") {
            p.catalog = match v {
                "gaia" => SpccCatalog::Gaia,
                "localgaia" => SpccCatalog::LocalGaia,
                _ => return Err(Error::param("spcc", format!("Invalid argument to {arg}, aborting."))),
            };
        } else if arg == "-narrowband" {
            p.narrowband = true;
        } else if let Some(v) = arg.strip_prefix("-rwl=") {
            p.nb_center[0] = Some(number_arg(v, arg, "spcc")?);
        } else if let Some(v) = arg.strip_prefix("-gwl=") {
            p.nb_center[1] = Some(number_arg(v, arg, "spcc")?);
        } else if let Some(v) = arg.strip_prefix("-bwl=") {
            p.nb_center[2] = Some(number_arg(v, arg, "spcc")?);
        } else if let Some(v) = arg.strip_prefix("-rbw=") {
            p.nb_bandwidth[0] = Some(number_arg(v, arg, "spcc")?);
        } else if let Some(v) = arg.strip_prefix("-gbw=") {
            p.nb_bandwidth[1] = Some(number_arg(v, arg, "spcc")?);
        } else if let Some(v) = arg.strip_prefix("-bbw=") {
            p.nb_bandwidth[2] = Some(number_arg(v, arg, "spcc")?);
        } else if let Some(v) = arg.strip_prefix("-monosensor=") {
            p.mono_sensor = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("-oscsensor=") {
            p.osc_sensor = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("-rfilter=") {
            p.r_filter = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("-gfilter=") {
            p.g_filter = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("-bfilter=") {
            p.b_filter = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("-oscfilter=") {
            p.osc_filter = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("-osclpf=") {
            p.osc_lpf = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("-whiteref=") {
            p.white_ref = Some(v.to_string());
        } else if let Some(v) = arg.strip_prefix("-bgmethod=") {
            p.bg_method = super::spcc_options::BgMethod::parse(v)
                .ok_or_else(|| Error::param("spcc", format!("Invalid argument to {arg}, aborting.")))?;
        } else if arg == "-matrix" {
            p.matrix = true;
        } else if let Some(v) = arg.strip_prefix("-gradient=") {
            p.gradient = match v {
                "poly2" => Some(2),
                "poly3" => Some(3),
                _ => return Err(Error::param("spcc", format!("Invalid argument to {arg}, aborting."))),
            };
        } else if arg == "-nocheck" {
            p.nocheck = true;
        } else if arg == "-atmos" {
            p.atmos = true;
        } else if arg == "-slp" {
            p.pressure_is_slp = true;
        } else if let Some(v) = arg.strip_prefix("-obsheight=") {
            p.obs_height = number_arg(v, arg, "spcc")?;
        } else if let Some(v) = arg.strip_prefix("-pressure=") {
            p.pressure_hpa = number_arg(v, arg, "spcc")?;
        } else {
            return Err(Error::param("spcc", format!("Invalid argument {arg}, aborting.")));
        }
    }
    if p.narrowband {
        if p.nb_center.iter().any(Option::is_none) || p.nb_bandwidth.iter().any(Option::is_none) {
            return Err(Error::param(
                "spcc",
                "narrowband mode needs -rwl=, -gwl=, -bwl=, -rbw=, -gbw= and -bbw=: no SPCC defaults are stored, aborting.",
            ));
        }
        let centers = p.nb_center.map(Option::unwrap_or_default);
        let widths = p.nb_bandwidth.map(Option::unwrap_or_default);
        if centers.iter().any(|wl| !(380.0..=700.0).contains(wl)) {
            return Err(Error::param("spcc", "NB wavelength out of range (must be 380 <= wl <= 700)"));
        }
        if widths.iter().any(|bw| !(1.0..=40.0).contains(bw)) {
            return Err(Error::param("spcc", "NB bandwidth out of range (must be 1.0 <= wl <= 40.0)"));
        }
    }
    serde_json::to_value(SpccArgsJson::from(&p)).map_err(|e| Error::Internal { op: "spcc".into(), message: e.to_string() })
}

/// The JSON form of [`SpccArgs`], so the parsed options survive the registry round trip.
#[derive(serde::Serialize, serde::Deserialize)]
struct SpccArgsJson {
    mono_sensor: Option<String>,
    osc_sensor: Option<String>,
    r_filter: Option<String>,
    g_filter: Option<String>,
    b_filter: Option<String>,
    osc_filter: Option<String>,
    osc_lpf: Option<String>,
    white_ref: Option<String>,
    narrowband: bool,
    nb_center: [Option<f64>; 3],
    nb_bandwidth: [Option<f64>; 3],
    bgtol: (f64, f64),
    limit_mag: Option<(f64, bool)>,
    catalog: String,
    atmos: bool,
    obs_height: f64,
    pressure_hpa: f64,
    pressure_is_slp: bool,
    /// The narrowband centres as the dialog edits them: one positive wavelength per channel,
    /// `None` (or zero) when the channel is not narrowband.
    #[serde(default)]
    rwl: Option<f64>,
    #[serde(default)]
    gwl: Option<f64>,
    #[serde(default)]
    bwl: Option<f64>,
    /// The two halves of `-bgtol=`, both positive as the dialog shows them.
    #[serde(default)]
    bgtol_lo: Option<f64>,
    #[serde(default)]
    bgtol_hi: Option<f64>,
    #[serde(default)]
    bg_method: String,
    #[serde(default)]
    matrix: bool,
    #[serde(default)]
    gradient: String,
    #[serde(default)]
    nocheck: bool,
}

impl From<&SpccArgs> for SpccArgsJson {
    fn from(p: &SpccArgs) -> Self {
        SpccArgsJson {
            mono_sensor: p.mono_sensor.clone(),
            osc_sensor: p.osc_sensor.clone(),
            r_filter: p.r_filter.clone(),
            g_filter: p.g_filter.clone(),
            b_filter: p.b_filter.clone(),
            osc_filter: p.osc_filter.clone(),
            osc_lpf: p.osc_lpf.clone(),
            white_ref: p.white_ref.clone(),
            narrowband: p.narrowband,
            nb_center: p.nb_center,
            nb_bandwidth: p.nb_bandwidth,
            bgtol: p.bgtol,
            limit_mag: p.limit_mag.map(|m| match m {
                LimitMag::Absolute(v) => (v, false),
                LimitMag::Offset(v) => (v, true),
            }),
            catalog: match p.catalog {
                SpccCatalog::Gaia => "gaia".into(),
                SpccCatalog::LocalGaia => "localgaia".into(),
            },
            atmos: p.atmos,
            obs_height: p.obs_height,
            pressure_hpa: p.pressure_hpa,
            pressure_is_slp: p.pressure_is_slp,
            rwl: p.nb_center[0],
            gwl: p.nb_center[1],
            bwl: p.nb_center[2],
            bgtol_lo: Some(-p.bgtol.0),
            bgtol_hi: Some(p.bgtol.1),
            bg_method: match p.bg_method {
                super::spcc_options::BgMethod::None => "none".into(),
                super::spcc_options::BgMethod::Simple => "simple".into(),
                super::spcc_options::BgMethod::Poly(d) => format!("poly{d}"),
            },
            matrix: p.matrix,
            gradient: p.gradient.map(|d| format!("poly{d}")).unwrap_or_default(),
            nocheck: p.nocheck,
        }
    }
}

fn args_from_json(value: &Value) -> Result<SpccArgs> {
    let j: SpccArgsJson =
        serde_json::from_value(value.clone()).map_err(|e| Error::Internal { op: "spcc".into(), message: e.to_string() })?;
    // The dialog writes an empty text field for "not given", and a zero wavelength for "the
    // channel is not narrowband": both mean `None` to the calibration.
    let curve = |s: Option<String>| s.filter(|t| !t.trim().is_empty());
    let wave = |v: Option<f64>| v.filter(|w| *w > 0.0);
    let nb_center = [wave(j.rwl).or(j.nb_center[0]), wave(j.gwl).or(j.nb_center[1]), wave(j.bwl).or(j.nb_center[2])];
    let bgtol = (j.bgtol_lo.map_or(j.bgtol.0, |v| -v.abs()), j.bgtol_hi.map_or(j.bgtol.1, f64::abs));
    Ok(SpccArgs {
        mono_sensor: curve(j.mono_sensor),
        osc_sensor: curve(j.osc_sensor),
        r_filter: curve(j.r_filter),
        g_filter: curve(j.g_filter),
        b_filter: curve(j.b_filter),
        osc_filter: curve(j.osc_filter),
        osc_lpf: curve(j.osc_lpf),
        white_ref: curve(j.white_ref),
        narrowband: j.narrowband,
        nb_center,
        nb_bandwidth: j.nb_bandwidth,
        bgtol,
        limit_mag: j.limit_mag.map(|(v, offset)| if offset { LimitMag::Offset(v) } else { LimitMag::Absolute(v) }),
        catalog: if j.catalog == "localgaia" { SpccCatalog::LocalGaia } else { SpccCatalog::Gaia },
        atmos: j.atmos,
        obs_height: j.obs_height,
        pressure_hpa: j.pressure_hpa,
        pressure_is_slp: j.pressure_is_slp,
        bg_method: super::spcc_options::BgMethod::parse(&j.bg_method).unwrap_or_default(),
        matrix: j.matrix,
        gradient: match j.gradient.as_str() {
            "poly2" => Some(2),
            "poly3" => Some(3),
            _ => None,
        },
        nocheck: j.nocheck,
    })
}

/// The index of a named object, `None` when no name matches; the reference compares the whole
/// string and never the prefix.
fn find_object(list: &[SpccObject], name: &str) -> Option<usize> {
    list.iter().position(|o| o.name == name)
}

/// `get_favourite_oscsensor`: exact match on the model of the sensor.
fn find_osc(list: &[OscSensor], name: &str) -> Option<usize> {
    list.iter().position(|s| s.model() == name)
}

const MISSING_OSC: &str =
    "Either the sensor or a filter / LPF was not specified as argument or guessable from previous use. Ensure all necessary data is set.";
const MISSING_MONO: &str =
    "Either the sensor or a filter was not specified as argument or guessable from previous use. Ensure all necessary data is set.";

/// Resolve the options against the database. AstroT stores no SPCC preferences, so every object
/// must be named on the command line; the reference falls back to its last used selection.
pub fn resolve(database: &SpccDatabase, args: &SpccArgs) -> Result<Selection> {
    let mono = args.mono_sensor.is_some() || args.r_filter.is_some() || args.g_filter.is_some() || args.b_filter.is_some();
    if mono {
        let sensor = args.mono_sensor.clone().ok_or_else(|| Error::param("spcc", MISSING_MONO))?;
        if find_object(&database.mono_sensors, &sensor).is_none() {
            return Err(Error::param("spcc", format!("The mono sensor \"{sensor}\" is not in the database, aborting.")));
        }
        let mut filters = [String::new(), String::new(), String::new()];
        for (channel, slot) in filters.iter_mut().enumerate() {
            let name = match channel {
                0 => &args.r_filter,
                1 => &args.g_filter,
                _ => &args.b_filter,
            };
            let name = name.clone().ok_or_else(|| Error::param("spcc", MISSING_MONO))?;
            if find_object(&database.mono_filters[channel], &name).is_none() {
                return Err(Error::param("spcc", format!("The filter \"{name}\" is not in the database for that channel, aborting.")));
            }
            *slot = name;
        }
        return Ok(Selection::Mono { sensor, filters });
    }
    let sensor = args.osc_sensor.clone().ok_or_else(|| Error::param("spcc", MISSING_OSC))?;
    let sensor_index = find_osc(&database.osc_sensors, &sensor)
        .ok_or_else(|| Error::param("spcc", format!("The OSC sensor \"{sensor}\" is not in the database, aborting.")))?;
    let filter = args.osc_filter.clone().unwrap_or_else(|| "No filter".to_string());
    if find_object(&database.osc_filters, &filter).is_none() {
        return Err(Error::param("spcc", format!("The filter \"{filter}\" is not in the database, aborting.")));
    }
    let is_dslr = database.osc_sensors[sensor_index].is_dslr;
    let lpf = args.osc_lpf.clone().unwrap_or_else(|| "Full spectrum (no filter)".to_string());
    if (args.osc_lpf.is_some() || is_dslr) && find_object(&database.osc_lpf, &lpf).is_none() {
        return Err(Error::param("spcc", format!("The LPF \"{lpf}\" is not in the database, aborting.")));
    }
    Ok(Selection::Osc { sensor, filter, lpf: if is_dslr || args.osc_lpf.is_some() { Some(lpf) } else { None } })
}

/// `get_spectrum_from_args`: the response of one channel, the sensor curve times the filter
/// curve, plus the DSLR low pass filter and the atmospheric model for an OSC sensor. The
/// reference applies the atmosphere to OSC sensors only, and skips the filters in narrowband mode.
pub fn channel_responses(database: &SpccDatabase, selection: &Selection, args: &SpccArgs) -> Result<[astrot_ops::spcc::XpSampled; 3]> {
    use astrot_ops::spcc::XpSampled;
    let curve_of = |object: &SpccObject| {
        XpSampled::from_curve(&object.curve.x, &object.curve.y)
            .map_err(|_| Error::param("spcc", format!("The curve of \"{}\" cannot be interpolated, aborting.", object.name)))
    };
    let mut out = [XpSampled::zeros(), XpSampled::zeros(), XpSampled::zeros()];
    match selection {
        Selection::Mono { sensor, filters } => {
            let sensor_object = database
                .mono_sensors
                .iter()
                .find(|o| &o.name == sensor)
                .ok_or_else(|| Error::param("spcc", format!("The mono sensor \"{sensor}\" is not in the database, aborting.")))?;
            for (channel, slot) in out.iter_mut().enumerate() {
                if args.narrowband {
                    *slot = curve_of(sensor_object)?;
                } else {
                    let filter = database.mono_filters[channel].iter().find(|o| o.name == filters[channel]).ok_or_else(|| {
                        Error::param("spcc", format!("The filter \"{}\" is not in the database, aborting.", filters[channel]))
                    })?;
                    *slot = curve_of(sensor_object)?;
                    slot.multiply(&curve_of(filter)?);
                }
            }
        }
        Selection::Osc { sensor, filter, lpf } => {
            let sensor = database
                .osc_sensors
                .iter()
                .find(|s| s.model() == sensor)
                .ok_or_else(|| Error::param("spcc", format!("The OSC sensor \"{sensor}\" is not in the database, aborting.")))?;
            let filter_object = database
                .osc_filters
                .iter()
                .find(|o| &o.name == filter)
                .ok_or_else(|| Error::param("spcc", format!("The filter \"{filter}\" is not in the database, aborting.")))?;
            for (channel, slot) in out.iter_mut().enumerate() {
                let Some(curve) = sensor.channel(channel) else {
                    return Err(Error::param(
                        "spcc",
                        format!("The OSC sensor \"{}\" has no curve for channel {channel}, aborting.", sensor.model()),
                    ));
                };
                *slot = curve_of(curve)?;
                if !args.narrowband {
                    slot.multiply(&curve_of(filter_object)?);
                }
                if let Some(lpf_name) = lpf {
                    let low_pass = database
                        .osc_lpf
                        .iter()
                        .find(|o| &o.name == lpf_name)
                        .ok_or_else(|| Error::param("spcc", format!("The LPF \"{lpf_name}\" is not in the database, aborting.")))?;
                    slot.multiply(&curve_of(low_pass)?);
                }
                if args.atmos {
                    let pressure = if args.pressure_is_slp {
                        astrot_ops::spcc::pressure_at_height(args.pressure_hpa, args.obs_height)
                    } else {
                        args.pressure_hpa
                    };
                    slot.multiply(&astrot_ops::spcc::atmosphere_spectrum(args.obs_height, pressure, astrot_ops::spcc::default_airmass()));
                }
            }
        }
    }
    Ok(out)
}

/// The folder of the local Gaia XP table: `xpsamp` beside the SPCC database, the shape
/// `XpStar::from_table_row` reads.
///
/// The reference keeps the same data in its own binary HEALPix chunks and reads them over HTTP
/// range requests; AstroT reads a plain table, which is what a user who has downloaded the
/// spectra can export, and falls back to the effective temperature of the catalogue when no
/// table is installed.
pub fn xp_table_dir() -> Option<PathBuf> {
    let database = database_dir().ok()?;
    let folder = database.join("xpsamp");
    folder.is_dir().then_some(folder)
}

/// Every spectrum of the local XP table, read once per command.
pub(super) fn load_xp_table() -> Vec<astrot_ops::spcc_gaia::XpStar> {
    // The table beside the database and the spectra of the Gaia Local Library.
    let dirs: Vec<PathBuf> = xp_table_dir().into_iter().chain(Some(super::gaia_library::library_xp_dir()).filter(|d| d.is_dir())).collect();
    let mut files: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|reader| reader.flatten().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "csv"))
        .collect();
    files.sort();
    let mut stars = Vec::new();
    for path in files {
        if let Ok(text) = std::fs::read_to_string(&path) {
            stars.extend(astrot_ops::spcc_gaia::read_xp_table(&text));
        }
    }
    stars
}

/// The spectrum of a catalogue star: the XP one when the local table holds it, the Planck
/// spectrum at the temperature of the catalogue otherwise.
fn star_spectrum(row: &astrot_net::Row, table: &[astrot_ops::spcc_gaia::XpStar], tolerance_deg: f64) -> astrot_ops::spcc_gaia::XpStar {
    // The match is by position: the table is a copy of the catalogue and a star of the field
    // sits within a fraction of an arcsecond of its own row.
    let nearest =
        table.iter().filter(|s| (s.ra - row.ra).abs() <= tolerance_deg && (s.dec - row.dec).abs() <= tolerance_deg).min_by(|a, b| {
            let da = (a.ra - row.ra).powi(2) + (a.dec - row.dec).powi(2);
            let db = (b.ra - row.ra).powi(2) + (b.dec - row.dec).powi(2);
            da.total_cmp(&db)
        });
    if let Some(star) = nearest {
        return star.clone();
    }
    let teff = row.teff.filter(|t| t.is_finite() && *t > 0.0).unwrap_or_else(|| {
        // No effective temperature: the colour of the star gives the one a star of that colour
        // would have, the same polynomial the PCC port uses.
        if let (Some(bp), Some(rp)) = (row.bmag, row.rpmag) {
            astrot_ops::pcc::bv_to_temp(astrot_ops::pcc::gaia_bp_rp_to_bv(bp - rp))
        } else if let (Some(bp), Some(g)) = (row.bmag, row.mag) {
            astrot_ops::pcc::bv_to_temp(astrot_ops::pcc::gaia_bp_rp_to_bv(bp - g))
        } else {
            6500.0
        }
    });
    astrot_ops::spcc_gaia::XpStar::from_blackbody(row.ra, row.dec, row.mag.unwrap_or(0.0), teff)
}

/// The line the reference prints for a channel of the white balance, `K%d: %5.3f`.
fn factor_line(channel: usize, value: f64) -> String {
    format!("K{channel}: {value:.3}")
}

/// What the photometry of the catalogue stars yields: the pairs the two fits run on, how many
/// stars were measured and how many the catalogue offered.
#[derive(Debug, Clone, Default)]
pub struct Measured {
    pub samples: Vec<astrot_ops::spcc_gaia::Sample>,
    pub measured: usize,
    pub offered: usize,
}

/// The photometry loop of `get_spcc_white_balance_coeffs`: for every catalogue star, the
/// spectrum gives the ratios the catalogue predicts and an aperture at its position gives the
/// ratios the frame measures.
///
/// `table` holds the XP spectra the local catalogue has; a star that is not there falls back to
/// the Planck spectrum at its effective temperature (see [`star_spectrum`]). A star whose
/// selection leaves the frame is dropped by `make_selection_around_a_star`, one whose photometry
/// is not valid by the aperture itself, exactly as the reference drops them. The stars are
/// projected at the date of the image, moved by their proper motions over `years` Julian years
/// from the epoch of the catalogue (`catalog_project_with_WCS`).
#[allow(clippy::too_many_arguments)] // the planes, the raster, the solution, the catalogue and the responses
pub fn measure_catalogue_stars(
    planes: &[Vec<f32>],
    width: usize,
    height: usize,
    wcs: &astrot_core::wcs::Wcs,
    rows: &[astrot_net::Row],
    years: f64,
    table: &[astrot_ops::spcc_gaia::XpStar],
    responses: &[astrot_ops::spcc::XpSampled; 3],
    ranges: &astrot_ops::spcc_gaia::ChannelRange,
    config: astrot_ops::pcc::ApertureConfig,
) -> Measured {
    use astrot_ops::spcc_gaia::Sample;
    let outer = config.outer;
    let mut out = Measured { offered: rows.len(), ..Measured::default() };
    for row in rows {
        let star = star_spectrum(row, table, 2.0 / 3600.0);
        let spectrum = star.relcount();
        let expected = astrot_ops::spcc_gaia::expected_fluxes(responses, &spectrum, ranges);
        let (ra, dec) = row.moved(years);
        let Some(pixel) = wcs.world_to_pixel(ra, dec) else { continue };
        let (px, py) = (pixel[0], pixel[1]);
        // `make_selection_around_a_star`: the box of the outer radius has to sit inside the frame.
        if !px.is_finite()
            || !py.is_finite()
            || px - outer <= 0.0
            || px + outer >= width as f64 - 1.0
            || py - outer <= 0.0
            || py + outer >= height as f64 - 1.0
        {
            continue;
        }
        let mut fluxes = [0.0_f64; 3];
        let mut no_phot = false;
        for channel in 0..3 {
            match astrot_ops::pcc::measure_flux(&planes[channel], width, height, px, py, config) {
                Some(flux) if flux > 0.0 => fluxes[channel] = flux,
                _ => {
                    no_phot = true;
                    break;
                }
            }
        }
        if no_phot {
            continue;
        }
        out.measured += 1;
        if let Some(sample) = Sample::new(expected, fluxes) {
            out.samples.push(sample);
        }
    }
    out
}

/// The lines `photometric_cc` writes once the two fits have converged: the fit summary, the
/// coefficients after renormalisation and the white balance factors of the three channels.
fn report_solution(solution: &astrot_ops::spcc_gaia::Solution, messages: &mut Vec<String>) {
    messages.push("SPCC Linear Fits".to_string());
    messages.push(format!("Image R/G = {} + {} * Catalog R/G (sigma: {})", solution.rg.intercept, solution.rg.slope, solution.rg.sigma));
    messages.push(format!("Image B/G = {} + {} * Catalog B/G (sigma: {})", solution.bg.intercept, solution.bg.slope, solution.bg.sigma));
    messages.push("After renormalization, the following coefficients are applied".to_string());
    messages.push("White balance factors:".to_string());
    for channel in 0..3 {
        messages.push(factor_line(channel, solution.k[channel]));
    }
}

/// `get_stats_coefficients` over the three planes with the tolerances of `-bgtol=`, then
/// `apply_photometric_color_correction`: every channel is scaled by its factor and shifted so its
/// background lands on the mean of the three, and the cards of the solution are written.
///
/// Returns the background of the three channels, which the JSON answer repeats.
fn apply_solution(img: &mut Image, solution: &astrot_ops::spcc_gaia::Solution, bgtol: (f64, f64)) -> [f64; 3] {
    let n = img.width() * img.height();
    let k = [solution.k[0] as f32, solution.k[1] as f32, solution.k[2] as f32];
    let bg;
    {
        let data = img.data_mut();
        let (p0, rest) = data.split_at_mut(n);
        let (p1, p2) = rest.split_at_mut(n);
        bg = [
            astrot_ops::pcc::robust_background(p0, bgtol.0, bgtol.1),
            astrot_ops::pcc::robust_background(p1, bgtol.0, bgtol.1),
            astrot_ops::pcc::robust_background(p2, bgtol.0, bgtol.1),
        ];
        astrot_ops::pcc::apply([p0, p1, p2], k, [bg[0] as f32, bg[1] as f32, bg[2] as f32]);
    }
    img.meta.set("SPCC_R", CardValue::Real(solution.k[0]), "Spectrophotometric calibration factor, red");
    img.meta.set("SPCC_G", CardValue::Real(solution.k[1]), "Spectrophotometric calibration factor, green");
    img.meta.set("SPCC_B", CardValue::Real(solution.k[2]), "Spectrophotometric calibration factor, blue");
    img.meta.set("SPCC_NST", CardValue::Real(solution.stars as f64), "Stars used by the SPCC calibration");
    img.meta.set("SPCC_WRG", CardValue::Real(solution.wrg), "White reference R/G ratio");
    img.meta.set("SPCC_WBG", CardValue::Real(solution.wbg), "White reference B/G ratio");
    bg
}

fn exec_spcc(e: &mut Engine, p: &Value) -> Result<Outcome> {
    use astrot_ops::spcc_gaia::{Solution, SpccError};

    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    // The engine refuses the command on monochrome images before it looks at anything else.
    if img.channels() != 3 {
        return Err(Error::param("spcc", "command is not for monochrome images, aborting."));
    }
    if astrot_core::wcs::Wcs::from_meta(&img.meta).is_none() {
        return Err(Error::param("spcc", "This command only works on plate solved images"));
    }
    let args = args_from_json(p)?;
    let database = load_database(&database_dir()?)?;
    let selection = resolve(&database, &args)?;
    let responses = channel_responses(&database, &selection, &args)?;
    // The centre wavelengths and bandwidths of the narrowband mode, as `do_pcc` fills them from
    // the preferences when the arguments leave them out (`com.pref.spcc.red_wl = 656.28`,
    // `green_wl = blue_wl = 500.70`, every bandwidth 6.0).
    let pref = [656.28, 500.70, 500.70];
    let pref_bw = [6.0, 6.0, 6.0];
    let centre = [0, 1, 2].map(|c| args.nb_center[c].unwrap_or(pref[c]));
    let bandwidth = [0, 1, 2].map(|c| args.nb_bandwidth[c].unwrap_or(pref_bw[c]));
    if args.narrowband {
        // The ranges `do_pcc` accepts once the arguments and the preferences are merged.
        if centre.iter().any(|wl| !(380.0..=700.0).contains(wl)) {
            return Err(Error::param("spcc", "NB wavelength out of range (must be 380 <= wl <= 700)"));
        }
        if bandwidth.iter().any(|bw| !(1.0..=40.0).contains(bw)) {
            return Err(Error::param("spcc", "NB bandwidth out of range (must be 1.0 <= wl <= 40.0)"));
        }
    }
    let ranges = astrot_ops::spcc_gaia::channel_ranges(args.narrowband, centre, bandwidth);
    for (channel, response) in responses.iter().enumerate() {
        if !response.is_finite() || response.integrate(ranges[channel].0, ranges[channel].1) <= 0.0 {
            return Err(Error::param("spcc", format!("The sensor and filter selection has no response in channel {channel}, aborting.")));
        }
    }
    // The white reference the factors are evaluated at, `selected_white_ref`: the average spiral
    // galaxy unless `-whiteref=` names another one.
    let white_name = args.white_ref.clone().unwrap_or_else(|| "Average Spiral Galaxy".to_string());
    let white_object = database
        .white_references
        .iter()
        .find(|o| o.name.eq_ignore_ascii_case(&white_name))
        .or_else(|| database.white_references.first())
        .ok_or_else(|| Error::param("spcc", "the database has no white reference, aborting."))?;
    let white = astrot_ops::spcc::XpSampled::from_curve(&white_object.curve.x, &white_object.curve.y)
        .map_err(|_| Error::param("spcc", format!("The white reference \"{}\" cannot be interpolated, aborting.", white_object.name)))?;
    let (wrg, wbg) = astrot_ops::spcc_gaia::white_ratios(&responses, &white, &ranges);
    let mut messages = vec![selection.message()];
    // The catalogue: the stars of the field, with the magnitude limit of the reference.
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| Error::param("spcc", "This command only works on plate solved images"))?;
    let (w, h) = (img.width(), img.height());
    let centre_world = wcs
        .pixel_to_world([w as f64 / 2.0, h as f64 / 2.0])
        .ok_or_else(|| Error::param("spcc", "the image centre cannot be projected through its WCS"))?;
    // `get_radius_deg`: `resolution * sqrt((width^2 + height^2) / 4)` from the mean pixel scale,
    // the half diagonal of the frame in degrees. The reference prints twice that, the diagonal.
    let scale = wcs.pixel_scale();
    let resolution = (scale[0].abs() + scale[1].abs()) * 0.5;
    let radius = resolution * ((w * w + h * h) as f64).sqrt() * 0.5 / 3600.0;
    // The magnitude limit: the brightest magnitude the frame can hold when `-limitmag=` leaves it
    // to the reference, then the cap of the remote Gaia XP catalogue (`min(mag, 17.6)`).
    let auto_mag = super::catalogue::compute_mag_limit_from_position_and_fov(
        centre_world[0],
        centre_world[1],
        radius * 2.0,
        super::catalogue::BRIGHTEST_STARS * 2,
    );
    let limit_mag = match args.limit_mag {
        Some(LimitMag::Absolute(v)) => v,
        Some(LimitMag::Offset(v)) => auto_mag + v,
        None => auto_mag,
    }
    .min(17.6);
    messages.push(format!(
        "Getting stars from online catalogue {} for PCC, with a radius of {:.2} degrees and limit magnitude {:.2}",
        "Gaia DR3 xp_sampled",
        radius * 2.0,
        limit_mag
    ));
    let rows = if args.catalog == SpccCatalog::LocalGaia {
        // The Gaia Local Library: no network.
        super::gaia_library::local_cone(
            centre_world[0],
            centre_world[1],
            radius.max(0.001),
            Some(limit_mag),
            super::catalogue::BRIGHTEST_STARS * 2,
        )
        .map_err(|err| Error::param("spcc", format!("the local Gaia catalogue: {err}")))?
    } else {
        let gaia_table = astrot_net::table("gaia")
            .or_else(|| astrot_net::table("gaiadr3"))
            .ok_or_else(|| Error::param("spcc", "the Gaia catalogue is not available; check the network"))?;
        astrot_core::live::flush(&mut messages);
        super::catalogue::stars_of_cone(
            e.online,
            gaia_table,
            centre_world,
            radius.max(0.001),
            limit_mag,
            super::catalogue::BRIGHTEST_STARS * 2,
        )
        .map_err(|err| Error::param("spcc", format!("the Gaia query failed: {err}")))?
    };
    // Both sources are Gaia DR3 positions at J2016.0: the archive and the local library.
    let years = super::catalogue::proper_motion_years(&img.meta, astrot_net::J2016);
    if !args.nocheck {
        let places: Vec<(f64, f64)> = rows.iter().map(|r| r.moved(years)).collect();
        super::wcs_check::check_image(e, img, &wcs, &places, "spcc")?;
    }
    let table = load_xp_table();
    if !table.is_empty() {
        messages.push(format!("{} Gaia XP spectra read from the local table", table.len()));
    }
    // The photometry settings of `photometric_cc`: the inner radius from the width of the stars
    // of the frame, the aperture at twice the FWHM (`0.5 * fwhm * auto_aperture_factor`, the
    // factor being 4.0 by default), and the valid pixel range of a float image.
    let (measured_fwhm, nb_detected) = super::stars::measure_image_fwhm_stars(e, img, 1)?;
    let fwhm = if nb_detected < 1 || measured_fwhm == 0.0 { 6.0 } else { f64::from(measured_fwhm) };
    let mut phot = super::stars::phot_set_for_image(e, img);
    phot.force_radius = false;
    phot.inner = 7.0f64.max(3.0 * fwhm);
    phot.outer = phot.inner + 10.0;
    messages.push(format!("Photometry radii set to {:.1} for inner and {:.1} for outer", phot.inner, phot.outer));
    let config = astrot_ops::pcc::ApertureConfig {
        aperture: 0.5 * fwhm * phot.auto_aperture_factor,
        inner: phot.inner,
        outer: phot.outer,
        minval: phot.minval,
        maxval: phot.maxval,
    };
    messages.push(if rows.len() == 1 {
        "Applying aperture photometry to 1 star.".to_string()
    } else {
        format!("Applying aperture photometry to {} stars.", rows.len())
    });
    let mut planes: Vec<Vec<f32>> = img.planes().take(3).map(<[f32]>::to_vec).collect();
    if args.bg_method != super::spcc_options::BgMethod::None {
        let mut parts = planes.iter_mut().map(Vec::as_mut_slice);
        let (Some(a), Some(b), Some(c)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(Error::param("spcc", "the image has no three channels, aborting."));
        };
        let mut trio: [&mut [f32]; 3] = [a, b, c];
        if super::spcc_options::remove_background(&mut trio, w, h, args.bg_method) {
            messages.push("Background model removed before the measurement of the stars.".to_string());
        }
    }
    let measured = measure_catalogue_stars(&planes, w, h, &wcs, &rows, years, &table, &responses, &ranges, config);
    let samples = measured.samples.clone();
    let offered = measured.offered;
    let measured = measured.measured;
    let excluded = offered.saturating_sub(measured);
    messages.push(if excluded == 1 {
        "1 star excluded from the calculation".to_string()
    } else {
        format!("{excluded} stars excluded from the calculation")
    });
    let solution: Solution = astrot_ops::spcc_gaia::solve(&samples, wrg, wbg).map_err(|err| match err {
        SpccError::NotEnoughStars => Error::param("spcc", format!("{} ({} usable of {} catalogue stars)", err, samples.len(), rows.len())),
        SpccError::Fit => Error::param("spcc", format!("Error: {err}. Check your sensor and filter selections are correct.")),
    })?;
    report_solution(&solution, &mut messages);
    // `get_stats_coefficients` and `apply_photometric_color_correction`: a flat background per
    // channel over the whole frame, and the offsets that pull the three of them together.
    let image = e.image_mut()?;
    if args.bg_method != super::spcc_options::BgMethod::None {
        let n = w * h;
        let (p0, rest) = image.data_mut().split_at_mut(n);
        let (p1, p2) = rest.split_at_mut(n);
        super::spcc_options::remove_background(&mut [p0, p1, p2], w, h, args.bg_method);
    }
    // The full matrix replaces the three factors: the image only gets its background pulled
    // together first, and the matrix then carries the colour.
    let matrix = if args.matrix { super::spcc_options::fit_matrix(&samples, solution.wrg, solution.wbg) } else { None };
    if args.matrix && matrix.is_none() {
        messages.push("Too few stars for the colour matrix: the three factors are kept.".to_string());
    }
    let applied = if matrix.is_some() { Solution { k: [1.0; 3], ..solution.clone() } } else { solution.clone() };
    let bg = apply_solution(image, &applied, args.bgtol);
    let n = w * h;
    let level = (bg[0] + bg[1] + bg[2]) / 3.0;
    {
        let (p0, rest) = image.data_mut().split_at_mut(n);
        let (p1, p2) = rest.split_at_mut(n);
        let mut trio: [&mut [f32]; 3] = [p0, p1, p2];
        if let Some(m) = matrix {
            super::spcc_options::apply_matrix(&mut trio, &m, [level; 3]);
            messages.push(format!(
                "Colour matrix: R {:.4} {:.4} {:.4} | B {:.4} {:.4} {:.4}",
                m[0][0], m[0][1], m[0][2], m[2][0], m[2][1], m[2][2]
            ));
        }
        if let Some(degree) = args.gradient
            && super::spcc_options::remove_chromatic_gradient(&mut trio, w, h, degree)
        {
            messages.push(format!("Chromatic gradient removed with a polynomial of degree {degree}."));
        }
    }
    image.meta.set("SPCC_R", CardValue::Real(solution.k[0]), "Spectrophotometric calibration factor, red");
    image.meta.set("SPCC_G", CardValue::Real(solution.k[1]), "Spectrophotometric calibration factor, green");
    image.meta.set("SPCC_B", CardValue::Real(solution.k[2]), "Spectrophotometric calibration factor, blue");
    let bg_mean = (bg[0] + bg[1] + bg[2]) / 3.0;
    messages.push("Background reference:".to_string());
    for (channel, value) in bg.iter().enumerate() {
        messages.push(format!("B{channel}: {:+.5e}", -value * solution.k[channel] + bg_mean));
    }
    let model_name = if matrix.is_some() { "matrix" } else { "diagonal" };
    let mat = matrix.unwrap_or([[solution.k[0], 0.0, 0.0], [0.0, solution.k[1], 0.0], [0.0, 0.0, solution.k[2]]]);
    Ok(Outcome {
        messages,
        data: Some(json!({
            "k": [solution.k[0], solution.k[1], solution.k[2]],
            "r": solution.k[0], "g": solution.k[1], "b": solution.k[2],
            "model": model_name,
            "matrix": mat,
            "stars": solution.stars,
            "excluded": excluded,
            "offered": offered,
            "rg": {"intercept": solution.rg.intercept, "slope": solution.rg.slope, "sigma": solution.rg.sigma},
            "bg": {"intercept": solution.bg.intercept, "slope": solution.bg.slope, "sigma": solution.bg.sigma},
            "white": {"rg": solution.wrg, "bg": solution.wbg},
            "background": bg,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "spcc",
            aliases: &["spectrophotometric_color_calibration", "sfcc", "sssc", "sssc_calibrate", "standard_star_calibration"],
            usage: "spcc [-limitmag=[+-]value] [-catalog={gaia|localgaia}] \
                { -monosensor=<name> -rfilter=<name> -gfilter=<name> -bfilter=<name> | -oscsensor=<model> [-oscfilter=<name>] [-osclpf=<name>] } \
                [-whiteref=<name>] [-narrowband [-rwl=] [-gwl=] [-bwl=] [-rbw=] [-gbw=] [-bbw=]] \
                [-bgtol=lower,upper] [-atmos [-obsheight=] [-pressure=] [-slp]] [-nocheck]",
            summary: "Spectrophotometric colour calibration against the Gaia XP spectra of the catalogue stars",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: true,
            parse: parse_spcc,
            exec: exec_spcc,
            params: &[],
        },
        CommandSpec {
            name: "spcc_list",
            aliases: &["spectral_list", "spcc_database"],
            usage: "spcc_list <oscsensor|monosensor|redfilter|greenfilter|bluefilter|oscfilter|osclpf|whiteref>",
            summary: "SPCC database: list the sensors, filters, low-pass filters or white references of the spectral database",
            origins: &[Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_spcc_list,
            exec: exec_spcc_list,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn object(type_name: &str, name: &str, channel: &str, unit: &str, xs: &[f64], ys: &[f64], range: f64) -> String {
        format!(
            r#"{{"type":"{type_name}","name":"{name}","model":"{name}","manufacturer":"M","dataSource":"S",
                "dataQualityMarker":2,"version":1,"channel":"{channel}",
                "wavelength":{{"units":"{unit}","value":{xs:?}}},"values":{{"range":{range},"value":{ys:?}}}}}"#
        )
    }

    fn mini_database(root: &Path) {
        let xs: Vec<f64> = (0..6).map(|i| 400.0 + 20.0 * i as f64).collect();
        let ys: Vec<f64> = (0..6).map(|i| 0.1 * (i + 1) as f64).collect();
        write(root, "mono/red.json", &format!("[{}]", object("MONO_FILTER", "Red filter", "RED GREEN", "nm", &xs, &ys, 1.0)));
        write(root, "mono/blue.json", &format!("[{}]", object("MONO_FILTER", "Blue filter", "BLUE", "nm", &xs, &ys, 1.0)));
        write(root, "mono/sensor.json", &format!("[{}]", object("MONO_SENSOR", "Mono one", "", "angstrom", &xs, &ys, 1.0)));
        write(
            root,
            "osc/filter.json",
            &format!(
                "[{},{}]",
                object("OSC_FILTER", "OSC filter", "", "nm", &xs, &ys, 1.0),
                object("WB_REF", "White", "", "micrometer", &[0.40, 0.42, 0.44, 0.46, 0.48, 0.50], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], 1.0)
            ),
        );
        write(root, "osc/none.json", &format!("[{}]", object("OSC_FILTER", "No filter", "", "nm", &xs, &ys, 1.0)));
        let red = object("OSC_SENSOR", "Sensor red", "RED", "nm", &xs, &ys, 1.0);
        let green = object("OSC_SENSOR", "Sensor green", "GREEN", "nm", &xs, &ys, 1.0);
        let blue = object("OSC_SENSOR", "Sensor blue", "BLUE", "nm", &xs, &ys, 1.0);
        write(root, "osc/sensor.json", &format!("[{blue},{red},{green}]"));
        write(root, "schema.json", "[]");
    }

    #[test]
    fn reads_and_sorts_the_database() {
        let root = std::env::temp_dir().join(format!("astrot-spcc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        mini_database(&root);
        let db = load_database(&root).unwrap();
        assert_eq!(db.mono_sensors.len(), 1);
        assert_eq!(db.mono_filters[0].len(), 1);
        assert_eq!(db.mono_filters[1].len(), 1);
        assert_eq!(db.mono_filters[2].len(), 1);
        assert_eq!(db.osc_filters.len(), 2);
        assert_eq!(db.white_references.len(), 1);
        assert_eq!(db.osc_sensors.len(), 1);
        let sensor = &db.osc_sensors[0];
        assert_eq!(sensor.model(), "Sensor red");
        assert_eq!(sensor.channel(0).unwrap().channel, CHANNEL_RED);
        assert_eq!(sensor.channel(1).unwrap().channel, CHANNEL_GREEN);
        assert_eq!(sensor.channel(2).unwrap().channel, CHANNEL_BLUE);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scales_units_and_normalises_the_white_reference() {
        let root = std::env::temp_dir().join(format!("astrot-spcc-units-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        mini_database(&root);
        let db = load_database(&root).unwrap();
        let sensor = &db.mono_sensors[0];
        assert!((sensor.curve.x[0] - 40.0).abs() < 1e-12);
        assert!((sensor.curve.x[5] - 50.0).abs() < 1e-12);
        let white = &db.white_references[0];
        assert!((white.curve.x[0] - 400.0).abs() < 1e-9);
        assert!((white.curve.x[5] - 500.0).abs() < 1e-9);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn spcc_args(v: &[&str]) -> SpccArgs {
        let args: Vec<String> = v.iter().map(|s| s.to_string()).collect();
        let value = parse_spcc(&args).unwrap();
        args_from_json(&value).unwrap()
    }

    #[test]
    fn parses_the_reference_options() {
        let p = spcc_args(&[
            "-bgtol=1.5,3",
            "-limitmag=+0.5",
            "-catalog=localgaia",
            "-oscsensor=Sensor red",
            "-oscfilter=OSC filter",
            "-whiteref=White",
            "-atmos",
            "-obsheight=1200",
            "-pressure=1000",
        ]);
        assert_eq!(p.bgtol, (-1.5, 3.0));
        assert_eq!(p.limit_mag, Some(LimitMag::Offset(0.5)));
        assert_eq!(p.catalog, SpccCatalog::LocalGaia);
        assert_eq!(p.osc_sensor.as_deref(), Some("Sensor red"));
        assert_eq!(p.osc_filter.as_deref(), Some("OSC filter"));
        assert_eq!(p.white_ref.as_deref(), Some("White"));
        assert!(p.atmos && p.pressure_is_slp);
        assert_eq!(p.obs_height, 1200.0);
        assert_eq!(p.pressure_hpa, 1000.0);
        let p = spcc_args(&["-limitmag=12.5"]);
        assert_eq!(p.limit_mag, Some(LimitMag::Absolute(12.5)));
        assert_eq!(p.bgtol, (-2.8, 2.0), "the defaults of do_pcc");
        assert_eq!(p.obs_height, 10.0);
        assert_eq!(p.pressure_hpa, 1013.25);
    }

    #[test]
    fn narrowband_needs_the_six_numbers_of_the_reference_ranges() {
        let p = spcc_args(&["-narrowband", "-rwl=656", "-gwl=500", "-bwl=460", "-rbw=7", "-gbw=7", "-bbw=7"]);
        assert!(p.narrowband);
        assert_eq!(p.nb_center, [Some(656.0), Some(500.0), Some(460.0)]);
        assert_eq!(p.nb_bandwidth, [Some(7.0); 3]);
        let err = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            parse_spcc(&args).unwrap_err().to_string()
        };
        assert!(err(&["-narrowband", "-rwl=656"]).contains("needs -rwl=, -gwl="));
        assert!(err(&["-narrowband", "-rwl=370", "-gwl=500", "-bwl=460", "-rbw=7", "-gbw=7", "-bbw=7"]).contains("380 <= wl <= 700"));
        assert!(err(&["-narrowband", "-rwl=656", "-gwl=500", "-bwl=460", "-rbw=50", "-gbw=7", "-bbw=7"]).contains("1.0 <= wl <= 40.0"));
    }

    #[test]
    fn rejects_unknown_and_malformed_arguments() {
        let bad = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            parse_spcc(&args).is_err()
        };
        assert!(bad(&["-narrowband=on"]));
        assert!(bad(&["-bgtol=0.05,2"]));
        assert!(bad(&["-bgtol=1"]));
        assert!(bad(&["-catalog=nomad"]));
        assert!(bad(&["-obsheight=high"]));
        assert!(bad(&["-pressure"]));
        assert!(bad(&["stray"]));
    }

    /// A DSLR named without its filters finds the default ones in the database of AstroT.
    #[test]
    fn a_dslr_without_filters_resolves_in_the_shipped_database() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/spcc-database");
        if !root.is_dir() {
            return;
        }
        let db = load_database(&root).unwrap();
        resolve(&db, &spcc_args(&["-oscsensor=Canon EOS 60D"])).unwrap();
    }

    #[test]
    fn resolves_exact_names_by_channel_and_model() {
        let root = std::env::temp_dir().join(format!("astrot-spcc-resolve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        mini_database(&root);
        let db = load_database(&root).unwrap();
        let mono = spcc_args(&["-monosensor=Mono one", "-rfilter=Red filter", "-gfilter=Red filter", "-bfilter=Blue filter"]);
        let selection = resolve(&db, &mono).unwrap();
        assert_eq!(
            selection,
            Selection::Mono { sensor: "Mono one".into(), filters: ["Red filter".into(), "Red filter".into(), "Blue filter".into()] }
        );
        assert_eq!(
            selection.message(),
            "SPCC will use mono senor \"Mono one\" and filters \"Red filter\", \"Red filter\" and \"Blue filter"
        );
        let wrong_channel = spcc_args(&["-monosensor=Mono one", "-rfilter=Red filter", "-gfilter=Red filter", "-bfilter=Red filter"]);
        assert!(resolve(&db, &wrong_channel).is_err(), "a red filter is not in the blue list");
        let osc = spcc_args(&["-oscsensor=Sensor red", "-oscfilter=OSC filter"]);
        let selection = resolve(&db, &osc).unwrap();
        assert_eq!(selection, Selection::Osc { sensor: "Sensor red".into(), filter: "OSC filter".into(), lpf: None });
        assert_eq!(selection.message(), "SPCC will use OSC sensor \"Sensor red\" and filter \"OSC filter\"");
        assert!(resolve(&db, &spcc_args(&["-oscsensor=Sensor re"])).is_err(), "names match exactly");
        assert!(resolve(&db, &spcc_args(&["-rfilter=Red filter"])).is_err(), "the sensor is required");
        let err = resolve(&db, &spcc_args(&["-oscfilter=OSC filter"])).unwrap_err().to_string();
        assert!(err.contains("Either the sensor or a filter"), "{err}");
        // Without -oscfilter the reference falls back to the "No filter" entry of the database.
        assert_eq!(
            resolve(&db, &spcc_args(&["-oscsensor=Sensor red"])).unwrap(),
            Selection::Osc { sensor: "Sensor red".into(), filter: "No filter".into(), lpf: None }
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_mono_response_is_the_product_of_sensor_and_filter() {
        let root = std::env::temp_dir().join(format!("astrot-spcc-response-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        mini_database(&root);
        let db = load_database(&root).unwrap();
        let args = spcc_args(&["-monosensor=Mono one", "-rfilter=Red filter", "-gfilter=Red filter", "-bfilter=Blue filter"]);
        let selection =
            Selection::Mono { sensor: "Mono one".into(), filters: ["Red filter".into(), "Red filter".into(), "Blue filter".into()] };
        let responses = channel_responses(&db, &selection, &args).unwrap();
        let sensor = astrot_ops::spcc::XpSampled::from_curve(&db.mono_sensors[0].curve.x, &db.mono_sensors[0].curve.y).unwrap();
        let filter = astrot_ops::spcc::XpSampled::from_curve(&db.mono_filters[0][0].curve.x, &db.mono_filters[0][0].curve.y).unwrap();
        for (channel, response) in responses.iter().enumerate().take(3) {
            for i in 0..astrot_ops::spcc::XP_LEN {
                let want = sensor.y[i] * filter.y[i];
                assert!((response.y[i] - want).abs() < 1e-15, "channel {channel} sample {i}");
            }
        }
        // Narrowband mode drops the filter.
        let mut nb = args.clone();
        nb.narrowband = true;
        nb.nb_center = [Some(440.0); 3];
        nb.nb_bandwidth = [Some(10.0); 3];
        let responses = channel_responses(&db, &selection, &nb).unwrap();
        assert!((responses[0].y[52] - sensor.y[52]).abs() < 1e-15);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn exec_refuses_without_an_image_or_a_plate_solve() {
        let mut e = Engine::new();
        assert!(exec_spcc(&mut e, &serde_json::json!({})).is_err());
        let mut grey = astrot_core::Image::new(4, 4, 1).unwrap();
        grey.meta = astrot_core::Metadata::default();
        e.image = Some(grey);
        let err = exec_spcc(&mut e, &serde_json::json!({})).unwrap_err().to_string();
        assert!(err.contains("not for monochrome images"), "{err}");
        let img = astrot_core::Image::new(4, 4, 3).unwrap();
        assert!(img.meta.cards.is_empty(), "a fresh image carries no WCS");
        e.image = Some(img);
        let err = exec_spcc(&mut e, &serde_json::json!({})).unwrap_err().to_string();
        assert!(err.contains("plate solved"), "{err}");
    }

    #[test]
    fn lists_match_the_reference_titles_and_prefixes() {
        let root = std::env::temp_dir().join(format!("astrot-spcc-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        mini_database(&root);
        let db = load_database(&root).unwrap();
        assert_eq!(db.list("oscsensor").unwrap().0, "OSC Sensors");
        assert_eq!(db.list("monosensor").unwrap().0, "Mono Sensors");
        assert_eq!(db.list("redfilter").unwrap().1, vec!["Red filter".to_string()]);
        assert_eq!(db.list("whiteref").unwrap().1, vec!["White".to_string()]);
        assert!(db.list("nonsense").is_none());
        let curves = curves_for_database(
            &db,
            &SpccViewerQuery {
                white_ref: "White".into(),
                mono_sensor: "Mono one".into(),
                r_filter: "Red filter".into(),
                // "Red filter" is tagged RED GREEN: the same record serves the G channel too,
                // so the curve list carries it once per channel with its own prefix.
                g_filter: "Red filter".into(),
                b_filter: "Blue filter".into(),
                osc_lpf: "Clear".into(),
                ..Default::default()
            },
        );
        assert_eq!(curves.len(), 5, "{curves:?}");
        assert_eq!(curves[0].role, SpccCurveRole::WhiteRef);
        assert!(curves[0].y.iter().copied().fold(0.0_f64, f64::max) <= 1.0 + 1e-12);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A three channel frame with a gaussian star at every position of `stars`, each channel
    /// peaking at the amplitude the entry carries, and the WCS of a plate solve.
    fn star_field(width: usize, height: usize, stars: &[(f64, f64, [f64; 3])], background: [f32; 3]) -> Image {
        let mut img = Image::new(width, height, 3).unwrap();
        let n = width * height;
        {
            let data = img.data_mut();
            let (p0, rest) = data.split_at_mut(n);
            let (p1, p2) = rest.split_at_mut(n);
            for (channel, plane) in [p0, p1, p2].into_iter().enumerate() {
                for value in plane.iter_mut() {
                    *value = background[channel];
                }
                for &(x, y, peak) in stars {
                    for py in 0..height {
                        for px in 0..width {
                            let dx = px as f64 - x;
                            let dy = py as f64 - y;
                            let r2 = dx * dx + dy * dy;
                            if r2 < 400.0 {
                                plane[py * width + px] += (peak[channel] * (-r2 / 8.0).exp()) as f32;
                            }
                        }
                    }
                }
            }
        }
        let mut meta = astrot_core::Metadata::default();
        meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
        meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
        meta.set("CRVAL1", CardValue::Real(150.0), "");
        meta.set("CRVAL2", CardValue::Real(2.0), "");
        meta.set("CRPIX1", CardValue::Real(width as f64 / 2.0), "");
        meta.set("CRPIX2", CardValue::Real(height as f64 / 2.0), "");
        meta.set("CD1_1", CardValue::Real(-1.0e-4), "");
        meta.set("CD1_2", CardValue::Real(0.0), "");
        meta.set("CD2_1", CardValue::Real(0.0), "");
        meta.set("CD2_2", CardValue::Real(1.0e-4), "");
        img.meta = meta;
        img
    }

    /// Three overlapping broad responses, one per channel, in nanometres as the XP grid wants.
    fn broad_responses() -> [astrot_ops::spcc::XpSampled; 3] {
        let curve = |centre: f64, width: f64| {
            let xs: Vec<f64> = (0..=20).map(|i| 350.0 + 35.0 * i as f64).collect();
            let ys: Vec<f64> = xs.iter().map(|x| (-((x - centre) / width).powi(2)).exp()).collect();
            astrot_ops::spcc::XpSampled::from_curve(&xs, &ys).unwrap()
        };
        [curve(650.0, 45.0), curve(550.0, 45.0), curve(450.0, 45.0)]
    }

    /// A catalogue row at the world position of a pixel, with an effective temperature.
    fn row_at(wcs: &astrot_core::wcs::Wcs, x: f64, y: f64, teff: f64) -> astrot_net::Row {
        let world = wcs.pixel_to_world([x, y]).expect("the pixel projects");
        astrot_net::Row {
            name: String::new(),
            ra: world[0],
            dec: world[1],
            mag: Some(12.0),
            bmag: None,
            rpmag: None,
            pmra: None,
            pmdec: None,
            teff: Some(teff),
        }
    }

    /// The aperture of the tests: wide enough for the synthetic stars and open to every value.
    fn test_aperture() -> astrot_ops::pcc::ApertureConfig {
        astrot_ops::pcc::ApertureConfig { aperture: 8.0, inner: 14.0, outer: 20.0, minval: -1.0, maxval: 10.0 }
    }

    /// The peaks of the stars of a field: the flux the catalogue predicts through the responses
    /// of the channels, scaled by `factors` and normalised so the green channel peaks at 0.3.
    fn peaks(teffs: &[f64], responses: &[astrot_ops::spcc::XpSampled; 3], factors: [f64; 3]) -> Vec<[f64; 3]> {
        let ranges = astrot_ops::spcc_gaia::channel_ranges(false, [0.0; 3], [0.0; 3]);
        teffs
            .iter()
            .map(|&teff| {
                let star = astrot_ops::spcc_gaia::XpStar::from_blackbody(0.0, 0.0, 12.0, teff).relcount();
                let flux = astrot_ops::spcc_gaia::expected_fluxes(responses, &star, &ranges);
                [0, 1, 2].map(|c| 0.3 * factors[c] * flux[c] / flux[1])
            })
            .collect()
    }

    #[test]
    fn the_photometry_of_the_catalogue_stars_recovers_a_colour_cast() {
        let positions: &[(f64, f64)] = &[(40.0, 40.0), (100.0, 45.0), (160.0, 55.0), (45.0, 110.0), (110.0, 120.0), (155.0, 165.0)];
        let teffs = [4000.0, 5000.0, 6000.0, 8000.0, 10000.0, 12000.0];
        let responses = broad_responses();
        // the red channel collects a fifth more than the green one, the blue a fifth less
        let factors = [1.2, 1.0, 0.8];
        let peaks = peaks(&teffs, &responses, factors);
        let stars: Vec<(f64, f64, [f64; 3])> = positions.iter().zip(&peaks).map(|(&(x, y), peak)| (x, y, *peak)).collect();
        let img = star_field(200, 200, &stars, [0.05, 0.05, 0.05]);
        let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta).unwrap();
        let rows: Vec<astrot_net::Row> = positions.iter().zip(teffs).map(|(&(x, y), teff)| row_at(&wcs, x, y, teff)).collect();
        let planes: Vec<Vec<f32>> = img.planes().map(<[f32]>::to_vec).collect();
        let ranges = astrot_ops::spcc_gaia::channel_ranges(false, [0.0; 3], [0.0; 3]);
        let measured = measure_catalogue_stars(&planes, 200, 200, &wcs, &rows, 0.0, &[], &responses, &ranges, test_aperture());
        assert_eq!(measured.offered, 6);
        assert_eq!(measured.measured, 6);
        assert_eq!(measured.samples.len(), 6, "every star of the field is measured");
        let solution = astrot_ops::spcc_gaia::solve(&measured.samples, 1.0, 1.0).unwrap();
        assert_eq!(solution.stars, 6);
        assert!((solution.rg.slope - 1.2).abs() < 0.02, "the red cast is recovered: {:?}", solution.rg);
        assert!((solution.bg.slope - 0.8).abs() < 0.02, "the blue cast is recovered: {:?}", solution.bg);
        assert!(solution.rg.intercept.abs() < 0.02, "no offset between the frame and the catalogue: {:?}", solution.rg);
        assert!(solution.bg.intercept.abs() < 0.02, "{:?}", solution.bg);
        // the factors undo the cast: red is pulled down by 1.2, blue raised by 0.8
        assert!((solution.k[0] * 1.2 - solution.k[1]).abs() < 0.02, "{:?}", solution.k);
        assert!((solution.k[2] * 0.8 - solution.k[1]).abs() < 0.02, "{:?}", solution.k);
        assert_eq!(solution.k[2], 1.0, "the factors are normalised by the largest");
    }

    #[test]
    fn the_stars_outside_the_selection_or_without_flux_are_excluded() {
        let positions: &[(f64, f64)] = &[(40.0, 40.0), (100.0, 45.0), (160.0, 55.0), (45.0, 110.0), (110.0, 120.0), (155.0, 165.0)];
        let teffs = [4000.0, 5000.0, 6000.0, 8000.0, 10000.0, 12000.0];
        let responses = broad_responses();
        let peaks = peaks(&teffs, &responses, [1.0, 1.0, 1.0]);
        let mut stars: Vec<(f64, f64, [f64; 3])> = positions.iter().zip(&peaks).map(|(&(x, y), peak)| (x, y, *peak)).collect();
        // A star the blue channel does not see at all: its aperture has no flux to measure.
        stars.push((120.0, 160.0, [peaks[0][0], peaks[0][1], 0.0]));
        // A zero blue pedestal makes its net blue flux exactly zero, independent of small
        // floating-point summation differences between CPU architectures.
        let img = star_field(200, 200, &stars, [0.05, 0.05, 0.0]);
        let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta).unwrap();
        let mut rows: Vec<astrot_net::Row> = positions.iter().zip(teffs).map(|(&(x, y), teff)| row_at(&wcs, x, y, teff)).collect();
        rows.push(row_at(&wcs, 5.0, 5.0, 6000.0));
        rows.push(row_at(&wcs, 120.0, 160.0, 4000.0));
        let planes: Vec<Vec<f32>> = img.planes().map(<[f32]>::to_vec).collect();
        let ranges = astrot_ops::spcc_gaia::channel_ranges(false, [0.0; 3], [0.0; 3]);
        let measured = measure_catalogue_stars(&planes, 200, 200, &wcs, &rows, 0.0, &[], &responses, &ranges, test_aperture());
        assert_eq!(measured.offered, 8);
        assert_eq!(measured.measured, 6, "the border star and the star without blue light are dropped");
        assert_eq!(measured.samples.len(), 6);
    }

    #[test]
    fn the_report_repeats_the_fit_and_the_factors_of_the_reference() {
        let solution = astrot_ops::spcc_gaia::Solution {
            rg: astrot_ops::spcc_gaia::Fit { intercept: 0.02, slope: 1.5, sigma: 0.1, inliers: 12 },
            bg: astrot_ops::spcc_gaia::Fit { intercept: -0.01, slope: 0.75, sigma: 0.2, inliers: 11 },
            wrg: 0.9,
            wbg: 1.1,
            k: [0.6, 0.8, 1.0],
            stars: 12,
        };
        let mut messages = Vec::new();
        report_solution(&solution, &mut messages);
        assert_eq!(
            messages,
            vec![
                "SPCC Linear Fits".to_string(),
                "Image R/G = 0.02 + 1.5 * Catalog R/G (sigma: 0.1)".to_string(),
                "Image B/G = -0.01 + 0.75 * Catalog B/G (sigma: 0.2)".to_string(),
                "After renormalization, the following coefficients are applied".to_string(),
                "White balance factors:".to_string(),
                "K0: 0.600".to_string(),
                "K1: 0.800".to_string(),
                "K2: 1.000".to_string(),
            ]
        );
        assert_eq!(factor_line(2, 0.9999), "K2: 1.000");
    }

    #[test]
    fn applying_the_solution_scales_the_channels_and_flattens_the_backgrounds() {
        let mut img = star_field(120, 120, &[(60.0, 60.0, [0.3, 0.3, 0.3])], [0.02, 0.05, 0.08]);
        let solution = astrot_ops::spcc_gaia::Solution {
            rg: astrot_ops::spcc_gaia::Fit { intercept: 0.0, slope: 1.0, sigma: 0.0, inliers: 9 },
            bg: astrot_ops::spcc_gaia::Fit { intercept: 0.0, slope: 1.0, sigma: 0.0, inliers: 9 },
            wrg: 1.0,
            wbg: 1.0,
            k: [0.9, 1.0, 1.1],
            stars: 9,
        };
        let bg = apply_solution(&mut img, &solution, (-2.8, 2.0));
        assert!((bg[0] - 0.02).abs() < 1e-6 && (bg[1] - 0.05).abs() < 1e-6 && (bg[2] - 0.08).abs() < 1e-6, "{bg:?}");
        let n = 120 * 120;
        let data = img.data_mut();
        let (p0, rest) = data.split_at_mut(n);
        let (p1, p2) = rest.split_at_mut(n);
        let after = [
            astrot_ops::pcc::robust_background(p0, -2.8, 2.0),
            astrot_ops::pcc::robust_background(p1, -2.8, 2.0),
            astrot_ops::pcc::robust_background(p2, -2.8, 2.0),
        ];
        // every channel comes out on the mean of the three backgrounds, 0.05 * 1.0
        for value in after {
            assert!((value - 0.05).abs() < 1e-5, "{after:?}");
        }
        // and the peak of the channel follows its factor
        let peak = |plane: &[f32]| plane.iter().copied().fold(f32::MIN, f32::max);
        assert!((peak(p0) - 0.9 * (0.3 + 0.02) - 0.05 + 0.9 * 0.02).abs() < 5e-3, "{}", peak(p0));
        assert!(peak(p2) > peak(p1) && peak(p1) > peak(p0));
        assert_eq!(img.meta.get_f64("SPCC_R"), Some(0.9));
        assert_eq!(img.meta.get_f64("SPCC_NST"), Some(9.0));
        assert_eq!(img.meta.get_f64("SPCC_WBG"), Some(1.0));
    }
}
