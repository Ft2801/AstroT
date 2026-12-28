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

//! The warnings before a stacking or a calibration starts: the settings that would spoil the
//! result with the frames there are, and the masters that do not belong to the lights. Each has a
//! button that corrects it; the run starts once they are settled, or anyway.

use egui::{Color32, RichText, Vec2};

use crate::app::{AstroTApp, Pending};
use crate::l10n::t;
use crate::seqtools::{PrepForm, StackingForm};
use crate::state::WindowKind;

/// How a warning is corrected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fix {
    Winsorized,
    Sigma3,
    Average,
    Normalize,
    FullScale,
    OpenRegistration,
    NoDark,
    NoFlat,
}

impl Fix {
    fn label(self) -> &'static str {
        match self {
            Fix::Winsorized => "Use Winsorized Sigma",
            Fix::Sigma3 => "Set to 3 Sigma",
            Fix::Average => "Use Mean with Rejection",
            Fix::Normalize => "Use Additive + Scaling",
            Fix::FullScale => "Set the Scale to 1",
            Fix::OpenRegistration => "Open Registration",
            Fix::NoDark => "Leave Out the Dark",
            Fix::NoFlat => "Leave Out the Flat",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Advice {
    pub text: String,
    /// The button that corrects it, when there is one.
    pub fix: Option<Fix>,
}

/// The warnings shown for a window.
#[derive(Debug, Clone)]
pub(crate) struct AdviceBox {
    window: u64,
    /// What the headers of the masters and of the lights say, for the calibration.
    masters: Option<Masters>,
    /// The working folder and the bytes of the samples the session saves, for the disk space.
    home: std::path::PathBuf,
    sample: u64,
    items: Vec<Advice>,
}

/// Share of the good values of a normal distribution beyond `k` deviations on one side.
fn tail(k: f64) -> f64 {
    // Abramowitz and Stegun 7.1.26, exact to 1.5e-7.
    let x = k / std::f64::consts::SQRT_2;
    let u = 1.0 / (1.0 + 0.327_591_1 * x);
    let poly = u * (0.254_829_592 + u * (-0.284_496_736 + u * (1.421_413_741 + u * (-1.453_152_027 + u * 1.061_405_429))));
    0.5 * poly * (-x * x).exp()
}

/// The warnings about the settings of the Stacking window. `cfa`: the frames are colour mosaics.
pub(crate) fn stacking_advice(f: &StackingForm, cfa: bool) -> Vec<Advice> {
    let n = f.files.iter().filter(|x| x.1).count() + f.nights.iter().map(|x| x.frames).sum::<usize>();
    let mut out = Vec::new();
    // Sum, maximum and minimum (star trails) are chosen for what they do.
    if n < 2 || f.method > 1 {
        return out;
    }
    let mut add = |text: String, fix: Fix| out.push(Advice { text, fix: Some(fix) });
    let count = n.to_string();
    if !f.drizzle && !f.seq.starts_with(crate::seqtools::REGISTER_PREFIX) {
        add(
            t("These frames are not registered. Unless the stars are already aligned, the stack comes out blurred or doubled.").to_string(),
            Fix::OpenRegistration,
        );
    }
    if f.method == 1 {
        // On a few frames the median is a sound choice.
        if n >= 10 {
            add(
                t("The median uses the frames less well than the mean: up to 25% more noise. The mean with rejection also removes satellites and cosmic rays.").to_string(),
                Fix::Average,
            );
        }
    } else {
        // The largest deviation a value can have within its own sample.
        let reach = (n as f64 - 1.0) / (n as f64).sqrt();
        let lowest = f.sig_low.min(f.sig_high);
        match f.rejection {
            0 if n >= 3 => {
                add(t("No rejection is chosen: satellites, planes and cosmic rays stay in the result.").to_string(), Fix::Winsorized)
            }
            7 if n < 16 => add(
                t("Generalized ESD needs many frames, and there are %1: with fewer than 16 it misses most of the outliers.")
                    .replace("%1", &count),
                Fix::Winsorized,
            ),
            2 if lowest >= reach => add(
                t("With %1 frames, Sigma Clipping at %2 sigma can never reject anything.")
                    .replace("%1", &count)
                    .replace("%2", &format!("{lowest:.1}")),
                Fix::Winsorized,
            ),
            2..=5 if lowest < 2.0 => add(
                t("A rejection at %1 sigma also throws away about %2% of the good values, and the noise goes up.")
                    .replace("%1", &format!("{lowest:.1}"))
                    .replace("%2", &format!("{:.0}", 100.0 * (tail(f.sig_low) + tail(f.sig_high)))),
                Fix::Sigma3,
            ),
            _ => {}
        }
        if f.norm == 0 && f.rejection != 0 {
            add(
                t("Without normalization the changes of the sky brightness between the frames mislead the rejection.").to_string(),
                Fix::Normalize,
            );
        }
    }
    let needed = if f.drizzle_scale >= 2.5 { 96 } else { 64 };
    if f.drizzle && cfa && f.drizzle_scale > 1.0 && n < needed {
        add(
            t("Drizzle at %1x on colour mosaic frames needs about %2 of them, and there are %3: the result would have holes and more noise.")
                .replace("%1", &format!("{:.1}", f.drizzle_scale))
                .replace("%2", &needed.to_string())
                .replace("%3", &count),
            Fix::FullScale,
        );
    }
    out
}

/// What the registration measured on the frames of a sequence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sampling {
    /// The median width of the stars, in pixels.
    pub fwhm: f64,
    pub frames: usize,
    /// How far the frames moved from one another (standard deviation), in pixels.
    pub moved: f64,
}

/// The scale of the drizzle that suits the frames, and why.
pub(crate) fn drizzle_scale_for(s: &Sampling, cfa: bool) -> (f64, &'static str) {
    // The frames the finer grid needs to have no holes: a colour mosaic gives each channel a
    // quarter or a half of the pixels.
    let needed = |scale: f64| match (cfa, scale > 1.5) {
        (true, _) => 64,
        (false, true) => 30,
        (false, false) => 20,
    };
    if s.fwhm >= 3.0 {
        return (1.0, "The stars are already well sampled: a larger scale would add pixels, not detail.");
    }
    if s.moved < 0.5 {
        return (1.0, "The frames did not move between one another: without dithering drizzle finds no detail between the pixels.");
    }
    let wanted = if s.fwhm < 2.0 { 2.0 } else { 1.5 };
    if s.frames >= needed(wanted) {
        return (wanted, "The stars are undersampled and the frames are enough: drizzle recovers detail.");
    }
    if s.frames >= needed(1.5) {
        return (1.5, "The stars are undersampled, but the frames are not enough for a larger scale.");
    }
    (1.0, "The stars are undersampled, but the frames are too few: a larger scale would leave holes and noise.")
}

/// Reads what the registration measured in the `.seq` file of a sequence.
pub(crate) fn sampling_of(file: &std::path::Path) -> Option<Sampling> {
    let text = std::fs::read_to_string(file).ok()?;
    let seq = astrot_seq::seqfile::Sequence::parse(&text, file.parent()?.to_path_buf()).ok()?;
    let regs = seq.regparam.get(seq.registration_layer().unwrap_or(0))?.as_ref()?;
    let used: Vec<_> = regs.iter().filter(|r| r.fwhm > 0.0).collect();
    if used.len() < 2 {
        return None;
    }
    let mut widths: Vec<f64> = used.iter().map(|r| f64::from(r.fwhm)).collect();
    widths.sort_by(f64::total_cmp);
    let n = used.len() as f64;
    let spread = |of: fn((f64, f64)) -> f64| {
        let v: Vec<f64> = used.iter().map(|r| of(r.translation())).collect();
        let mean = v.iter().sum::<f64>() / n;
        (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt()
    };
    Some(Sampling { fwhm: widths[widths.len() / 2], frames: used.len(), moved: spread(|t| t.0).max(spread(|t| t.1)) })
}

/// What a header says about how a frame was taken.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Shot {
    pub(crate) size: (usize, usize),
    pub(crate) exposure: Option<f64>,
    pub(crate) gain: Option<f64>,
    pub(crate) offset: Option<f64>,
    pub(crate) temperature: Option<f64>,
    pub(crate) filter: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Masters {
    light: Shot,
    dark: Option<Shot>,
    flat: Option<Shot>,
}

/// The header of a FITS frame; the other formats do not carry these values.
pub(crate) fn shot(path: &str) -> Option<Shot> {
    let (meta, w, h) = astrot_fits::read_metadata(path).ok()?;
    Some(shot_of(&meta, w, h))
}

pub(crate) fn shot_of(meta: &astrot_core::Metadata, w: usize, h: usize) -> Shot {
    let first = |keys: &[&str]| keys.iter().find_map(|k| meta.get_f64(k));
    Shot {
        size: (w, h),
        exposure: first(&["EXPTIME", "EXPOSURE"]).filter(|v| *v > 0.0),
        gain: first(&["GAIN"]),
        offset: first(&["OFFSET", "BLKLEVEL"]),
        temperature: first(&["CCD-TEMP"]),
        filter: meta.get_str("FILTER").map(|s| s.trim().to_string()).unwrap_or_default(),
    }
}

/// Reads the masters in use and the first light.
fn read_masters(f: &PrepForm) -> Option<Masters> {
    let light = shot(&f.first_light()?)?;
    let master = |on: bool, path: &str| (on && !path.trim().is_empty()).then(|| shot(&f.master_path(path))).flatten();
    Some(Masters { light, dark: master(f.use_dark, &f.dark), flat: master(f.use_flat, &f.flat) })
}

/// The warnings about the masters of the Calibration window.
pub(crate) fn masters_advice(f: &PrepForm, m: &Masters) -> Vec<Advice> {
    let l = &m.light;
    let mut out = Vec::new();
    let pair = |name: &str, master: String, light: String| {
        t("%1: %2 against %3 of the lights").replace("%1", t(name)).replace("%2", &master).replace("%3", &light)
    };
    let far = |a: Option<f64>, b: Option<f64>, by: f64| a.zip(b).filter(|(a, b)| (a - b).abs() > by);
    let size = |s: &Shot| format!("{}x{}", s.size.0, s.size.1);
    if let Some(d) = m.dark.as_ref().filter(|_| f.use_dark) {
        let mut why = Vec::new();
        if d.size != l.size {
            why.push(pair("Size", size(d), size(l)));
        }
        if !f.dark_optim
            && let Some((a, b)) = d.exposure.zip(l.exposure).filter(|(a, b)| (a - b).abs() > 0.05 * b)
        {
            why.push(pair("Exposure", format!("{a} s"), format!("{b} s")));
        }
        if let Some((a, b)) = far(d.gain, l.gain, 0.5) {
            why.push(pair("Gain", a.to_string(), b.to_string()));
        }
        if let Some((a, b)) = far(d.offset, l.offset, 0.5) {
            why.push(pair("Offset", a.to_string(), b.to_string()));
        }
        if let Some((a, b)) = far(d.temperature, l.temperature, astrot_engine::DARK_TEMPERATURE_TOLERANCE).filter(|_| !f.dark_optim) {
            why.push(pair("Temperature", format!("{a:.0} °C"), format!("{b:.0} °C")));
        }
        if !why.is_empty() {
            let text = t("The master dark was not taken like the lights, and would leave hot pixels or a wrong background.");
            out.push(Advice { text: format!("{text}\n{}", why.join("\n")), fix: Some(Fix::NoDark) });
        }
    }
    if let Some(d) = m.flat.as_ref().filter(|_| f.use_flat) {
        let mut why = Vec::new();
        if d.size != l.size {
            why.push(pair("Size", size(d), size(l)));
        }
        if !d.filter.is_empty() && !l.filter.is_empty() && !d.filter.eq_ignore_ascii_case(&l.filter) {
            why.push(pair("Filter", d.filter.clone(), l.filter.clone()));
        }
        if !why.is_empty() {
            let text = t("The master flat does not belong to the lights: its dust and its vignetting are not the ones of these frames.");
            out.push(Advice { text: format!("{text}\n{}", why.join("\n")), fix: Some(Fix::NoFlat) });
        }
    }
    out
}

impl AstroTApp {
    /// Whether the run of `window` can start now: true when there is nothing to warn about, or
    /// the warnings are off. Otherwise they are shown, and the run starts from there.
    pub(crate) fn advice_allows(&mut self, window: u64, kind: &WindowKind) -> bool {
        if !self.settings.run_warnings {
            return true;
        }
        let masters = match kind {
            WindowKind::Preprocessing(f) => read_masters(f),
            _ => None,
        };
        let home = self.session.engine.cwd.clone();
        let sample = if self.session.engine.save_format == astrot_core::SampleFormat::U16 { 2 } else { 4 };
        let items = advice_of(kind, masters.as_ref(), &home, sample);
        if items.is_empty() {
            return true;
        }
        self.advice = Some(AdviceBox { window, masters, home, sample, items });
        false
    }

    /// The warnings, modal over the whole window.
    pub(crate) fn advice_ui(&mut self, ctx: &egui::Context) {
        let Some(mut b) = self.advice.take() else { return };
        let Some(title) = self.state.window(b.window).map(|w| w.title.clone()) else { return };
        let (mut fix, mut run, mut cancel) = (None, false, false);
        let modal = crate::qt::modal(ctx, "astrot.advice").show(ctx, |ui| {
            ui.set_width(560.0);
            crate::qt::style(ui);
            ui.label(RichText::new(format!("{}: {}", t(&title), t("checks before the start"))).strong().size(18.0).color(Color32::WHITE));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 220.0).max(120.0)).show(ui, |ui| {
                for (i, item) in b.items.iter().enumerate() {
                    egui::Frame::NONE.fill(crate::qt::BASE).corner_radius(4).inner_margin(10).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(&item.text).color(Color32::WHITE));
                        let Some(f) = item.fix else { return };
                        ui.add_space(6.0);
                        let r = ui
                            .horizontal(|ui| {
                                ui.add(
                                    egui::Button::new(RichText::new(t(f.label())).color(Color32::WHITE))
                                        .fill(crate::theme::PALETTE.highlight)
                                        .min_size(Vec2::new(120.0, 26.0)),
                                )
                            })
                            .inner;
                        self.note_rect(&format!("advice.fix.{i}"), r.rect);
                        if r.clicked() {
                            fix = Some(f);
                        }
                    });
                    ui.add_space(6.0);
                }
            });
            // the box on the left and the buttons on the right, on one row
            crate::qt::row(ui, |ui| {
                let mut off = !self.settings.run_warnings;
                if ui.checkbox(&mut off, t("Do not show these warnings again")).changed() {
                    self.settings.run_warnings = !off;
                    if let Err(err) = self.settings.save() {
                        self.session.log(crate::session::LogLevel::Warning, format!("the settings could not be saved: {err}"));
                    }
                }
                let buttons = |ui: &mut egui::Ui| {
                    let r = ui.add(egui::Button::new(t("Start Anyway")).min_size(Vec2::new(110.0, 26.0)));
                    self.note_rect("advice.run", r.rect);
                    run = r.clicked();
                    let r = ui.add(egui::Button::new(t("Cancel")).min_size(Vec2::new(90.0, 26.0)));
                    self.note_rect("advice.cancel", r.rect);
                    cancel = r.clicked();
                };
                crate::qt::right(ui, buttons);
            });
            cancel |= ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        if cancel || modal.should_close() {
            return;
        }
        if run {
            self.advice_go = Some(b.window);
            return;
        }
        if let Some(fix) = fix {
            if fix == Fix::OpenRegistration {
                self.pending.push(Pending::Ui(crate::menus::UiAction::Registration));
                return;
            }
            let Some(w) = self.state.window_mut(b.window) else { return };
            apply(&mut w.kind, fix);
            b.items = advice_of(&w.kind, b.masters.as_ref(), &b.home, b.sample);
            if b.items.is_empty() {
                self.advice_go = Some(b.window);
                return;
            }
        }
        self.advice = Some(b);
    }
}

fn space_advice(kind: &WindowKind, home: &std::path::Path, sample: u64) -> Option<Advice> {
    let need = crate::space::needed(kind, home, sample)?;
    let (bytes, free) = crate::space::short_of_space(&need)?;
    let text = t("This run writes about %1 GB in %3, and its disk has %2 GB free: it would stop half way. Free some space, or work in a folder of another disk.")
        .replace("%1", &crate::space::gigabytes(bytes))
        .replace("%2", &crate::space::gigabytes(free))
        .replace("%3", &need.dir.display().to_string());
    Some(Advice { text, fix: None })
}

fn advice_of(kind: &WindowKind, masters: Option<&Masters>, home: &std::path::Path, sample: u64) -> Vec<Advice> {
    let mut out = match kind {
        WindowKind::Stacking(f) => stacking_advice(f, f.drizzle && f.first_is_mosaic()),
        WindowKind::Preprocessing(f) => masters.map(|m| masters_advice(f, m)).unwrap_or_default(),
        _ => Vec::new(),
    };
    out.extend(space_advice(kind, home, sample));
    out
}

fn apply(kind: &mut WindowKind, fix: Fix) {
    match kind {
        WindowKind::Stacking(f) => match fix {
            Fix::Winsorized | Fix::Average => {
                f.method = 0;
                f.rejection = 5;
                (f.sig_low, f.sig_high) = (3.0, 3.0);
                f.rejection_values_of = 5;
            }
            Fix::Sigma3 => (f.sig_low, f.sig_high) = (3.0, 3.0),
            Fix::Normalize => f.norm = 3,
            Fix::FullScale => f.drizzle_scale = 1.0,
            _ => {}
        },
        WindowKind::Preprocessing(f) => match fix {
            Fix::NoDark => f.use_dark = false,
            Fix::NoFlat => f.use_flat = false,
            _ => {}
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(frames: usize) -> StackingForm {
        let mut f = StackingForm::new(String::new());
        f.files = (0..frames).map(|i| (format!("r_{i}.fit"), true)).collect();
        f.seq = format!("{}light_", crate::seqtools::REGISTER_PREFIX);
        f
    }

    fn fixes(f: &StackingForm, cfa: bool) -> Vec<Fix> {
        stacking_advice(f, cfa).into_iter().filter_map(|a| a.fix).collect()
    }

    #[test]
    fn the_defaults_on_registered_frames_give_no_warning() {
        assert!(fixes(&form(5), true).is_empty() && fixes(&form(200), true).is_empty());
    }

    #[test]
    fn the_drizzle_scale_follows_the_stars_the_frames_and_the_dithering() {
        let scale = |fwhm, frames, moved, cfa| drizzle_scale_for(&Sampling { fwhm, frames, moved }, cfa).0;
        assert_eq!(scale(3.4, 200, 5.0, false), 1.0, "well sampled");
        assert_eq!(scale(1.7, 200, 0.1, false), 1.0, "no dithering");
        assert_eq!((scale(1.7, 200, 5.0, true), scale(1.7, 30, 5.0, false)), (2.0, 2.0));
        assert_eq!((scale(1.7, 25, 5.0, false), scale(2.4, 100, 5.0, true)), (1.5, 1.5));
        assert_eq!((scale(1.7, 50, 5.0, true), scale(1.7, 10, 5.0, false)), (1.0, 1.0), "too few frames");
    }

    #[test]
    fn each_bad_setting_has_its_correction() {
        let set = |frames: usize, edit: &dyn Fn(&mut StackingForm)| {
            let mut f = form(frames);
            edit(&mut f);
            f
        };
        let cases: [(StackingForm, Fix); 8] = [
            (set(10, &|f| f.rejection = 0), Fix::Winsorized),
            (set(15, &|f| f.rejection = 7), Fix::Winsorized),
            (set(9, &|f| f.rejection = 2), Fix::Winsorized),
            (set(30, &|f| f.sig_low = 1.5), Fix::Sigma3),
            (set(30, &|f| f.method = 1), Fix::Average),
            (set(30, &|f| f.norm = 0), Fix::Normalize),
            (
                set(30, &|f| {
                    f.drizzle = true;
                    f.drizzle_scale = 2.0;
                }),
                Fix::FullScale,
            ),
            (set(30, &|f| f.seq = String::new()), Fix::OpenRegistration),
        ];
        for (f, fix) in cases {
            assert_eq!(fixes(&f, true), [fix]);
            if fix != Fix::OpenRegistration {
                let mut kind = WindowKind::Stacking(Box::new(f));
                apply(&mut kind, fix);
                let WindowKind::Stacking(f) = kind else { continue };
                assert!(fixes(&f, true).is_empty(), "{fix:?} settles it");
            }
        }
        // Eleven frames are enough for 3 sigma, and star trails are left alone.
        assert!(fixes(&set(11, &|f| f.rejection = 2), true).is_empty());
        assert!(fixes(&set(30, &|f| (f.method, f.seq) = (3, String::new())), true).is_empty());
    }

    #[test]
    fn the_masters_are_compared_with_the_lights() {
        let light = Shot {
            size: (100, 80),
            exposure: Some(300.0),
            gain: Some(100.0),
            offset: Some(50.0),
            temperature: Some(-10.0),
            filter: "Ha".into(),
        };
        let mut f = PrepForm::new(String::new());
        let same = Masters { light: light.clone(), dark: Some(light.clone()), flat: Some(Shot { exposure: Some(2.0), ..light.clone() }) };
        assert!(masters_advice(&f, &same).is_empty());
        let other = Masters {
            dark: Some(Shot { exposure: Some(120.0), gain: Some(0.0), temperature: Some(5.0), ..light.clone() }),
            flat: Some(Shot { filter: "OIII".into(), ..light.clone() }),
            light,
        };
        let found = masters_advice(&f, &other);
        assert_eq!(found.iter().filter_map(|a| a.fix).collect::<Vec<_>>(), [Fix::NoDark, Fix::NoFlat]);
        assert_eq!(found[0].text.lines().count(), 4, "{}", found[0].text);
        f.use_dark = false;
        f.use_flat = false;
        assert!(masters_advice(&f, &other).is_empty());
    }

    #[test]
    fn the_tail_is_the_one_of_the_normal_distribution() {
        assert!((tail(1.0) - 0.158_655).abs() < 1e-5 && (tail(3.0) - 0.001_35).abs() < 1e-5);
    }
}
