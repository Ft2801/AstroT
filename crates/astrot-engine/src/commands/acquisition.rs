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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The summary of an acquisition from the headers of its frames: how many there are, how long
//! they add up to, by filter and by night, with the gain and the temperature of the sensor.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::astrobin::{Frame, frame_of, has_gain, night_date};

/// The frames of one filter.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterTotal {
    pub name: String,
    pub frames: usize,
    pub seconds: f64,
    /// Frames and exposure in seconds, the longest exposure first.
    pub exposures: Vec<(usize, f64)>,
    /// The gains, without repeats.
    pub gains: Vec<String>,
    /// The coldest and the warmest sensor temperature.
    pub temperature: Option<(f64, f64)>,
}

/// What the headers of the frames of a stack say together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Acquisition {
    pub targets: Vec<String>,
    pub frames: usize,
    pub seconds: f64,
    pub filters: Vec<FilterTotal>,
    /// Night (`YYYY-MM-DD`, the evening it began), frames and seconds.
    pub nights: Vec<(String, usize, f64)>,
    /// The frames whose header could not be read, or has no exposure.
    pub unread: usize,
}

struct Header {
    frame: Frame,
    target: String,
    temperature: Option<f64>,
}

/// The header of a frame, read without its pixels where the format allows it.
fn header(path: &PathBuf) -> Option<Header> {
    let ext = path.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let meta = match ext.as_str() {
        "fit" | "fits" | "fts" | "fz" => astrot_fits::read_metadata(path).ok()?.0,
        _ => astrot_io::load(path).ok()?.meta,
    };
    Some(Header {
        frame: frame_of(&meta),
        target: meta.get_str("OBJECT").map(astrot_core::names::object).unwrap_or_default(),
        temperature: meta.get_f64("CCD-TEMP"),
    })
}

fn add_once(list: &mut Vec<String>, value: &str) {
    if !value.is_empty() && !list.iter().any(|v| v == value) {
        list.push(value.to_string());
    }
}

fn summarize(headers: &[Option<Header>], offset: chrono::FixedOffset) -> Acquisition {
    let mut out = Acquisition { frames: headers.len(), ..Acquisition::default() };
    let mut nights: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut exposures: BTreeMap<String, BTreeMap<i64, usize>> = BTreeMap::new();
    for h in headers {
        let Some(h) = h else {
            out.unread += 1;
            continue;
        };
        let seconds = h.frame.exposure;
        if seconds <= 0.0 {
            out.unread += 1;
        }
        out.seconds += seconds;
        add_once(&mut out.targets, &h.target);
        let night = night_date(&h.frame.date_obs, true, offset);
        if night != "0" {
            let n = nights.entry(night).or_default();
            n.0 += 1;
            n.1 += seconds;
        }
        let name = if h.frame.filter == "Unknown" { "" } else { h.frame.filter.as_str() };
        *exposures.entry(name.to_string()).or_default().entry((seconds * 1000.0).round() as i64).or_default() += 1;
        let at = out.filters.iter().position(|f| f.name == name).unwrap_or_else(|| {
            out.filters.push(FilterTotal {
                name: name.to_string(),
                frames: 0,
                seconds: 0.0,
                exposures: Vec::new(),
                gains: Vec::new(),
                temperature: None,
            });
            out.filters.len() - 1
        });
        let f = &mut out.filters[at];
        f.frames += 1;
        f.seconds += seconds;
        if has_gain(&h.frame.gain) {
            add_once(&mut f.gains, &h.frame.gain);
        }
        if let Some(t) = h.temperature {
            f.temperature = Some(f.temperature.map_or((t, t), |(lo, hi)| (lo.min(t), hi.max(t))));
        }
    }
    for f in &mut out.filters {
        f.exposures = exposures.remove(&f.name).unwrap_or_default().into_iter().rev().map(|(ms, n)| (n, ms as f64 / 1000.0)).collect();
    }
    out.filters.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
    out.nights = nights.into_iter().map(|(d, (n, s))| (d, n, s)).collect();
    out
}

/// What more time would give a stack of `seconds`: the seconds added, about a quarter, a half and
/// the whole of the present ones in round figures, and the share of the noise they take away
/// (which goes with the square root of the time).
pub fn integration_forecast(seconds: f64) -> Vec<(f64, f64)> {
    const MINUTES: [f64; 20] = [
        1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 45.0, 60.0, 90.0, 120.0, 180.0, 240.0, 300.0, 420.0, 600.0, 900.0, 1200.0, 1800.0, 3000.0, 6000.0,
    ];
    if seconds.is_nan() || seconds <= 0.0 {
        return Vec::new();
    }
    let mut out: Vec<(f64, f64)> = Vec::new();
    for share in [0.25, 0.5, 1.0] {
        let far = |m: &f64| (m * 60.0 / (seconds * share)).ln().abs();
        let Some(more) = MINUTES.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map(|m| m * 60.0) else { continue };
        if out.last().is_none_or(|l| more > l.0) {
            out.push((more, 1.0 - (seconds / (seconds + more)).sqrt()));
        }
    }
    out
}

/// Reads the headers of `files` and adds them up.
pub fn acquisition_summary(files: &[PathBuf]) -> Acquisition {
    let headers: Vec<Option<Header>> = astrot_seq::parallel::map_ordered(files, 16, header);
    summarize(&headers, *chrono::Local::now().offset())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(filter: &str, exposure: f64, date: &str, gain: &str, temperature: f64) -> Option<Header> {
        Some(Header {
            frame: Frame { filter: filter.into(), exposure, date_obs: date.into(), gain: gain.into(), ..Frame::default() },
            target: "M 42".into(),
            temperature: Some(temperature),
        })
    }

    #[test]
    fn the_frames_add_up_by_filter_and_by_night() {
        let utc = chrono::FixedOffset::east_opt(0).expect("utc");
        let headers = [
            frame("Ha", 300.0, "2026-01-10T22:00:00", "100", -10.0),
            frame("Ha", 300.0, "2026-01-11T02:00:00", "100", -9.5),
            frame("Ha", 60.0, "2026-01-11T21:00:00", "0", -10.1),
            frame("OIII", 300.0, "2026-01-11T22:00:00", "200", -10.0),
            None,
        ];
        let a = summarize(&headers, utc);
        assert_eq!((a.frames, a.seconds, a.unread), (5, 960.0, 1));
        assert_eq!(a.targets, ["M 42"]);
        assert_eq!(a.nights, [("2026-01-10".to_string(), 2, 600.0), ("2026-01-11".to_string(), 2, 360.0)]);
        let ha = &a.filters[0];
        assert_eq!((ha.name.as_str(), ha.frames, ha.seconds), ("Ha", 3, 660.0));
        assert_eq!(ha.exposures, [(2, 300.0), (1, 60.0)]);
        assert_eq!(ha.gains, ["100"]);
        assert_eq!(ha.temperature, Some((-10.1, -9.5)));
        assert_eq!(a.filters[1].name, "OIII");
    }

    #[test]
    fn the_forecast_follows_the_square_root_of_the_time() {
        let f = integration_forecast(4.0 * 3600.0);
        assert_eq!(f.iter().map(|x| x.0 / 3600.0).collect::<Vec<_>>(), [1.0, 2.0, 4.0]);
        // four hours more on four: 1 - 1 / sqrt(2)
        assert!((f[2].1 - 0.292_893).abs() < 1e-5 && (f[0].1 - (1.0 - (0.8_f64).sqrt())).abs() < 1e-12);
        assert!(integration_forecast(0.0).is_empty());
    }

    #[test]
    fn frames_without_a_filter_have_an_empty_name() {
        let utc = chrono::FixedOffset::east_opt(0).expect("utc");
        let a = summarize(&[frame("Unknown", 30.0, "", "0", 5.0)], utc);
        assert_eq!(a.filters[0].name, "");
        assert!(a.nights.is_empty() && a.filters[0].gains.is_empty());
    }
}
