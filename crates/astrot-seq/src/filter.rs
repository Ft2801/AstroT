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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use crate::seqfile::{RegParam, Sequence};
use astrot_core::cfmt::fmt_g;

/// One `-filter-<name>=` value: a literal, a percentage (`%`) or a k-sigma factor (`k`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FilterArg {
    pub value: f32,
    pub percent: f32,
    pub ksigma: bool,
}

impl FilterArg {
    fn active(&self) -> bool {
        self.percent > 0.0 || self.value > 0.0
    }
    fn conflicting(&self) -> bool {
        self.percent > 0.0 && self.value > 0.0
    }
}

/// `struct seq_filter_config`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FilterConfig {
    pub included: bool,
    pub fwhm: FilterArg,
    pub wfwhm: FilterArg,
    pub round: FilterArg,
    pub bkg: FilterArg,
    pub nbstars: FilterArg,
    pub quality: FilterArg,
}

/// C `strtof` prefix parse: the value and the remaining text, `None` when nothing parses.
fn strtof_prefix(s: &str) -> Option<(f32, &str)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let digits_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut nd = i - digits_start;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let f0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        nd += i - f0;
    }
    if nd == 0 {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let e0 = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > e0 {
            i = j;
        }
    }
    let v: f32 = s[start..i].parse().ok()?;
    Some((v, &s[i..]))
}

/// `parse_filter_args` on one word. `None` when the word is not a filter option; otherwise
/// the message the engine logs, if any (the option is then ignored, as in the engine).
pub fn parse_filter_arg(word: &str, cfg: &mut FilterConfig) -> Option<Option<String>> {
    let slot: &mut FilterArg = if word.starts_with("-filter-fwhm=") {
        &mut cfg.fwhm
    } else if word.starts_with("-filter-wfwhm=") {
        &mut cfg.wfwhm
    } else if word.starts_with("-filter-round=") || word.starts_with("-filter-roundness=") {
        &mut cfg.round
    } else if word.starts_with("-filter-qual=") || word.starts_with("-filter-quality=") {
        &mut cfg.quality
    } else if word.starts_with("-filter-bkg=") || word.starts_with("-filter-background=") {
        &mut cfg.bkg
    } else if word.starts_with("-filter-nbstars=") {
        &mut cfg.nbstars
    } else if word.starts_with("-filter-incl") {
        cfg.included = true;
        return Some(None);
    } else {
        return None;
    };
    let value = &word[word.find('=').map_or(word.len(), |p| p + 1)..];
    if value.is_empty() {
        return Some(Some(format!("Missing argument to {word}, aborting.")));
    }
    match strtof_prefix(value) {
        None => Some(Some(format!("Could not parse argument `{value}' to the filter `{word}', aborting."))),
        Some((v, rest)) => {
            if rest.starts_with('%') || rest.starts_with('k') {
                slot.percent = v;
                slot.ksigma = rest.starts_with('k');
            } else {
                slot.value = v;
            }
            Some(None)
        }
    }
}

/// The individual criteria (`seq_filter_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    Included,
    Fwhm,
    WeightedFwhm,
    Roundness,
    Background,
    NbStars,
    Quality,
}

/// A filtering criterion: no filter (all images), one filter or several (`seq_filter_multiple`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Criterion {
    pub filters: Vec<(FilterKind, f64)>,
}

fn reg_of(seq: &Sequence, i: usize) -> Option<&RegParam> {
    let layer = seq.registration_layer()?;
    seq.regparam.get(layer)?.as_ref()?.get(i)
}

fn accepts_one(seq: &Sequence, i: usize, kind: FilterKind, param: f64) -> bool {
    if kind == FilterKind::Included {
        return seq.imgparam.get(i).is_some_and(|p| p.incl);
    }
    let Some(r) = reg_of(seq, i) else { return false };
    match kind {
        FilterKind::Included => seq.imgparam.get(i).is_some_and(|p| p.incl),
        FilterKind::Fwhm => r.fwhm > 0.0 && f64::from(r.fwhm) <= param,
        FilterKind::WeightedFwhm => r.weighted_fwhm > 0.0 && f64::from(r.weighted_fwhm) <= param,
        FilterKind::Roundness => r.roundness > 0.0 && f64::from(r.roundness) >= param,
        FilterKind::Background => r.roundness > 0.0 && f64::from(r.background_lvl) <= param,
        FilterKind::NbStars => r.roundness > 0.0 && r.number_of_stars >= param as i32,
        FilterKind::Quality => r.quality > 0.0 && r.quality >= param,
    }
}

impl Criterion {
    /// No filter: every image is processed (`seq_filter_all`).
    pub fn all() -> Self {
        Self::default()
    }

    /// Only the selected images (`seq_filter_included`).
    pub fn included(seq: &Sequence) -> Self {
        Self { filters: vec![(FilterKind::Included, f64::from(seq.selnum))] }
    }

    pub fn is_all(&self) -> bool {
        self.filters.is_empty()
    }

    pub fn accepts(&self, seq: &Sequence, i: usize) -> bool {
        self.filters.iter().all(|&(k, p)| accepts_one(seq, i, k, p))
    }

    /// `compute_nb_filtered_images`.
    pub fn count(&self, seq: &Sequence) -> usize {
        (0..seq.number.max(0) as usize).filter(|&i| self.accepts(seq, i)).count()
    }

    /// The accepted image indices, in sequence order.
    pub fn indices(&self, seq: &Sequence) -> Vec<usize> {
        (0..seq.number.max(0) as usize).filter(|&i| self.accepts(seq, i)).collect()
    }

    /// `describe_filter`, without the trailing new line.
    pub fn describe(&self, seq: &Sequence) -> String {
        let total = self.count(seq);
        match self.filters.as_slice() {
            [] => format!("Processing all images in the sequence ({})", seq.number),
            [(k, p)] => describe_one(seq, *k, *p, total),
            many => {
                let mut s = String::new();
                for (f, &(k, p)) in many.iter().enumerate() {
                    let n = Criterion { filters: vec![(k, p)] }.count(seq);
                    let mut d = describe_one(seq, k, p, n);
                    if f > 0 {
                        let mut c = d.chars();
                        if let Some(first) = c.next() {
                            d = first.to_ascii_lowercase().to_string() + c.as_str();
                        }
                    }
                    s.push_str(&d);
                    s.push_str(", ");
                }
                s.push_str(&format!("for a total of images processed of {total})"));
                s
            }
        }
    }

    /// `describe_filter_for_history`.
    pub fn history(&self) -> String {
        let one = |k: FilterKind, p: f64| match k {
            FilterKind::Included => "filter selected".to_string(),
            FilterKind::Fwhm => format!("filter FWHM < {p:.3}"),
            FilterKind::WeightedFwhm => format!("Filter WFWHM < {p:.3}"),
            FilterKind::Roundness => format!("filter roundness > {p:.3}"),
            FilterKind::Quality => format!("filter quality > {p:.3}"),
            FilterKind::Background => format!("filter background > {p:.3}"),
            FilterKind::NbStars => format!("filter nb_stars > {}", p as i32),
        };
        match self.filters.as_slice() {
            [] => "filter all".into(),
            [(k, p)] => one(*k, *p),
            many => many.iter().map(|&(k, p)| one(k, p)).collect::<Vec<_>>().join(", "),
        }
    }
}

fn describe_one(seq: &Sequence, kind: FilterKind, p: f64, n: usize) -> String {
    let what = match kind {
        FilterKind::Included => return format!("Processing only selected images in the sequence ({})", seq.selnum),
        FilterKind::Fwhm => "with a FWHM lower or equal than",
        FilterKind::WeightedFwhm => "with a weighted FWHM lower or equal than",
        FilterKind::Roundness => "with a roundness higher or equal than",
        FilterKind::Quality => "with a quality higher or equal than",
        FilterKind::Background => "with a background lower or equal than",
        FilterKind::NbStars => "with a number of stars higher or equal than",
    };
    format!("Processing images of the sequence {what} {} ({n})", fmt_g(p))
}

/// Double-double accumulator standing in for GSL's x87 `long double` recurrences.
#[derive(Clone, Copy)]
struct Dd(f64, f64);

impl Dd {
    fn two_sum(a: f64, b: f64) -> Dd {
        let s = a + b;
        let bb = s - a;
        Dd(s, (a - (s - bb)) + (b - bb))
    }
    fn add(self, o: Dd) -> Dd {
        let s = Dd::two_sum(self.0, o.0);
        let t = s.1 + self.1 + o.1;
        Dd::two_sum(s.0, t)
    }
    fn mul(self, o: Dd) -> Dd {
        let p = self.0 * o.0;
        let e = self.0.mul_add(o.0, -p);
        Dd::two_sum(p, e + self.0 * o.1 + self.1 * o.0)
    }
    fn div_f(self, d: f64) -> Dd {
        let q = self.0 / d;
        let r = self.add(Dd(-(q * d), -q.mul_add(d, -(q * d))));
        Dd::two_sum(q, r.0 / d)
    }
    fn neg(self) -> Dd {
        Dd(-self.0, -self.1)
    }
}

/// `gsl_stats_mean`.
fn gsl_mean(v: &[f64]) -> f64 {
    let mut m = Dd(0.0, 0.0);
    for (i, &x) in v.iter().enumerate() {
        m = m.add(Dd(x, 0.0).add(m.neg()).div_f((i + 1) as f64));
    }
    m.0
}

/// `gsl_stats_sd`.
fn gsl_sd(v: &[f64]) -> f64 {
    let n = v.len();
    let mean = gsl_mean(v);
    let mut var = Dd(0.0, 0.0);
    for (i, &x) in v.iter().enumerate() {
        let delta = Dd::two_sum(x, -mean);
        var = var.add(delta.mul(delta).add(var.neg()).div_f((i + 1) as f64));
    }
    (var.0 * (n as f64 / (n as f64 - 1.0))).sqrt()
}

fn gsl_median_sorted(v: &[f64]) -> f64 {
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    let (lhs, rhs) = ((n - 1) / 2, n / 2);
    if lhs == rhs { v[lhs] } else { (v[lhs] + v[rhs]) / 2.0 }
}

fn selector(kind: FilterKind) -> fn(&RegParam) -> f64 {
    match kind {
        FilterKind::Fwhm => |r| f64::from(r.fwhm),
        FilterKind::WeightedFwhm => |r| f64::from(r.weighted_fwhm),
        FilterKind::Roundness => |r| f64::from(r.roundness),
        FilterKind::Quality => |r| r.quality,
        FilterKind::Background => |r| f64::from(r.background_lvl),
        FilterKind::NbStars | FilterKind::Included => |r| f64::from(r.number_of_stars),
    }
}

/// `generic_compute_accepted_value`.
fn accepted_percent(seq: &Sequence, percent: f64, lower_is_better: bool, kind: FilterKind, log: &mut Vec<String>) -> f64 {
    let Some(reg) = seq.registration_layer().and_then(|l| seq.regparam.get(l)).and_then(Option::as_ref) else {
        return 0.0;
    };
    let n = seq.number.max(0) as usize;
    let extreme = if lower_is_better { f64::MAX } else { f64::MIN_POSITIVE };
    let sel = selector(kind);
    let mut val: Vec<f64> = (0..n)
        .map(|i| {
            let d = reg.get(i).map_or(0.0, sel);
            if d <= 0.0 { extreme } else { d }
        })
        .collect();
    val.sort_by(f64::total_cmp);
    let with_data = if val.last() != Some(&extreme) {
        n
    } else {
        let k = val.iter().position(|&v| v == extreme).unwrap_or(n);
        log.push(format!(
            "Warning: some images don't have information available for best images selection, using only available data ({k} images on {n})."
        ));
        k
    };
    let images = with_data as f64 - 1.0;
    if lower_is_better {
        let t = val[(percent * images / 100.0) as i32 as usize];
        if t == extreme { 0.0 } else { t }
    } else {
        val[((100.0 - percent) * images / 100.0) as i32 as usize]
    }
}

/// `generic_compute_accepted_value_with_rejection`.
fn accepted_ksigma(seq: &Sequence, k: f64, lower_is_better: bool, kind: FilterKind, log: &mut Vec<String>) -> f64 {
    let Some(reg) = seq.registration_layer().and_then(|l| seq.regparam.get(l)).and_then(Option::as_ref) else {
        return 0.0;
    };
    let factor = if lower_is_better { 1.0 } else { -1.0 };
    let total = seq.number.max(0) as usize;
    let sel = selector(kind);
    let mut val: Vec<f64> = (0..total).filter_map(|i| reg.get(i).map(sel)).filter(|&d| d > 0.0).map(|d| d * factor).collect();
    let mut n = val.len();
    if n == 0 {
        return 0.0;
    }
    if n < total {
        log.push(format!(
            "Warning: some images don't have information available for best images selection, using only available data ({n} images on {total})."
        ));
    }
    val.sort_by(f64::total_cmp);
    loop {
        let m = gsl_median_sorted(&val[..n]);
        let s = gsl_sd(&val[..n]);
        let t = m + k * s;
        let mut j = 0;
        for i in (1..=n).rev() {
            if val[i - 1] > t {
                j += 1;
            } else {
                break;
            }
        }
        n -= j;
        if j == 0 || n == 0 {
            break;
        }
    }
    if n == 0 {
        return 0.0;
    }
    factor * val[n - 1]
}

fn accepted(seq: &Sequence, a: &FilterArg, lower_is_better: bool, kind: FilterKind, log: &mut Vec<String>) -> f64 {
    if a.value > 0.0 {
        return f64::from(a.value);
    }
    if a.ksigma {
        accepted_ksigma(seq, f64::from(a.percent), lower_is_better, kind, log)
    } else {
        accepted_percent(seq, f64::from(a.percent), lower_is_better, kind, log)
    }
}

/// `convert_parsed_filter_to_filter`: the criterion and the lines the engine logs, or the error.
pub fn convert(cfg: &FilterConfig, seq: &Sequence, log: &mut Vec<String>) -> Result<Criterion, String> {
    if cfg.fwhm.conflicting() || cfg.wfwhm.conflicting() || cfg.round.conflicting() || cfg.quality.conflicting() {
        return Err("Sequence filter: values can only be either literal or percent".into());
    }
    let mut c = Criterion::default();
    if cfg.included {
        c.filters.push((FilterKind::Included, f64::from(seq.selnum)));
        log.push(format!("Using selected images filter ({}/{} of the sequence)", seq.selnum, seq.number));
    }
    let specs: [(&FilterArg, FilterKind, bool, &str); 6] = [
        (&cfg.fwhm, FilterKind::Fwhm, true, "Using star FWHM images filter (below"),
        (&cfg.wfwhm, FilterKind::WeightedFwhm, true, "Using star weighted FWHM images filter (below"),
        (&cfg.round, FilterKind::Roundness, false, "Using star roundness images filter (above"),
        (&cfg.bkg, FilterKind::Background, true, "Using image background filter (below"),
        (&cfg.nbstars, FilterKind::NbStars, false, "Using number of stars filter (above"),
        (&cfg.quality, FilterKind::Quality, false, "Using image quality filter (below"),
    ];
    for (a, kind, lower, text) in specs {
        if a.active() {
            let p = accepted(seq, a, lower, kind, log);
            c.filters.push((kind, p));
            log.push(format!("{text} {p:.6})"));
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_forms() {
        let mut c = FilterConfig::default();
        assert_eq!(parse_filter_arg("-filter-fwhm=80%", &mut c), Some(None));
        assert_eq!(c.fwhm, FilterArg { value: 0.0, percent: 80.0, ksigma: false });
        assert_eq!(parse_filter_arg("-filter-round=2k", &mut c), Some(None));
        assert!(c.round.ksigma);
        assert_eq!(parse_filter_arg("-filter-bkg=0.25", &mut c), Some(None));
        assert_eq!(c.bkg.value, 0.25);
        assert!(matches!(parse_filter_arg("-filter-wfwhm=", &mut c), Some(Some(m)) if m.starts_with("Missing argument")));
        assert!(matches!(parse_filter_arg("-filter-wfwhm=abc", &mut c), Some(Some(m)) if m.starts_with("Could not parse")));
        assert_eq!(parse_filter_arg("-filter-included", &mut c), Some(None));
        assert!(c.included);
        assert_eq!(parse_filter_arg("-prefix=x", &mut c), None);
    }

    #[test]
    fn gsl_moments() {
        let v = [1.0, 2.0, 3.0, 4.0, 10.0];
        assert!((gsl_mean(&v) - 4.0).abs() < 1e-15);
        let sd = gsl_sd(&v);
        assert!((sd - 3.535_533_905_932_737_8).abs() < 1e-14);
        assert_eq!(gsl_median_sorted(&v), 3.0);
        assert_eq!(gsl_median_sorted(&v[..4]), 2.5);
    }
}
