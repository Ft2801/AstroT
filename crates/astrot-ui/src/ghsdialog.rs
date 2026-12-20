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

use astrot_core::Image;
use astrot_stretch::ghs_dialog::evaluate_curve;
use astrot_stretch::ght::{ColourModel, GhtParams, StretchType};
use astrot_stretch::{ChannelMask, ClipMode};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::Value;

use crate::theme::PALETTE;

/// The depth of the histograms and of the curve the panel draws: fine enough for the dark end of
/// a linear frame, where the stretch spreads a few hundredths of the range over the whole plot.
pub const BINS: usize = crate::histplot::BINS;

/// The number of bins of the clipping histograms, the one the `ghs` command measures on.
pub const CLIP_BINS: usize = 1024;

/// The smallest height of the panel, `ScriptHistogram.minHeight` in the scripting surface.
pub const MIN_HEIGHT: f32 = 120.0;

/// What the panel draws: the per-channel histograms, the ghost of the frame before the stretch,
/// the transfer curve and the clipping statistics.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PanelData {
    /// One array of [`BINS`] counts for every channel of the frame.
    pub per_channel: Vec<Vec<u32>>,
    /// The same arrays as they were when the dialog opened: the faint overlay.
    pub ghost: Vec<Vec<u32>>,
    /// The transfer, sampled at [`BINS`] points spread over the input range.
    pub curve: Vec<f32>,
    /// Samples under LP, per channel.
    pub below: [u64; 3],
    /// Samples over HP, per channel.
    pub above: [u64; 3],
    /// Samples of every channel.
    pub total: [u64; 3],
    /// `computeClippingStats` of the stretched frame: the shares of the samples at or
    /// under 0 and at or over 1 after the stretch.
    pub stretched_clip: (f64, f64),
}

/// The three switches of the widget: `logScale`, `showGrid` and `showCurve`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelState {
    pub log_scale: bool,
    pub show_grid: bool,
    pub show_curve: bool,
}

impl Default for PanelState {
    fn default() -> Self {
        // ScriptHistogram's defaults: no logarithm, grid on, curve on.
        Self { log_scale: false, show_grid: true, show_curve: true }
    }
}

/// The GHS parameters the dialog holds, read off the values of its rows. The keys are the ones
/// of the `ghs` command, so the line the panel draws can be compared with what Apply runs.
pub fn params_from_values(values: &Value) -> GhtParams {
    let number = |key: &str, default: f32| values.get(key).and_then(Value::as_f64).map(|v| v as f32).unwrap_or(default);
    let choice = |key: &str| values.get(key).and_then(Value::as_str).map(str::to_string).unwrap_or_default();
    let stretch = match choice("stretch").as_str() {
        "PayneInverse" => StretchType::PayneInverse,
        "Asinh" => StretchType::Asinh,
        "InvAsinh" => StretchType::InvAsinh,
        "Linear" => StretchType::Linear,
        _ => StretchType::PayneNormal,
    };
    let colour = match choice("colour").as_str() {
        "HumanLuminance" => ColourModel::HumanLuminance,
        "EvenLuminance" => ColourModel::EvenLuminance,
        "Saturation" => ColourModel::Saturation,
        _ => ColourModel::Independent,
    };
    let clip = ClipMode::parse(choice("clip").as_str()).unwrap_or(ClipMode::Clip);
    let enabled = |key: &str| values.get(key).and_then(Value::as_bool).unwrap_or(true);
    let channels = ChannelMask([enabled("channel_red"), enabled("channel_green"), enabled("channel_blue")]);
    GhtParams {
        d: number("d", 0.0),
        b: number("b", 0.0),
        sp: number("sp", 0.0),
        lp: number("lp", 0.0),
        hp: number("hp", 1.0),
        bp: number("bp", 0.0),
        stretch,
        colour,
        clip,
        channels,
    }
}

/// The per-channel histograms over [0, 1], the `computeHistogram` the dialog feeds the widget.
///
/// The samples are clamped into the range, so the two end bins count what lies outside: a frame
/// normalised to unity puts its clipped pixels in the first and the last bin, which is what the
/// two red bars of the widget mark.
pub fn histogram(image: &Image, bins: usize) -> Vec<Vec<u32>> {
    let bins = bins.max(1);
    let channels = image.channels();
    let mut out = vec![vec![0u32; bins]; channels];
    let scale = (bins - 1) as f32;
    for (channel, plane) in image.planes().enumerate() {
        // The counts of the blocks of the plane are added together: the same histogram, on
        // every core.
        let counts = crate::parx::histogram(plane, bins, |value| {
            value.is_finite().then(|| ((value.clamp(0.0, 1.0) * scale).round() as usize).min(bins - 1))
        });
        for (slot, c) in out[channel].iter_mut().zip(counts) {
            *slot = u32::try_from(c).unwrap_or(u32::MAX);
        }
    }
    out
}

/// The transfer curve sampled at `bins` points over the input range: the LUT `setCurve` takes.
pub fn curve_lut(params: &GhtParams, bins: usize) -> Vec<f32> {
    let bins = bins.max(2);

    crate::parx::collect_range(bins, |i| evaluate_curve(params, i as f32 / (bins - 1) as f32))
}

/// The clipping statistics of the frame under `params`: the samples under LP, the ones over HP
/// and the size of every channel, counted on [`CLIP_BINS`] bins as the `ghs` command does.
pub fn clip_counts(image: &Image, params: &GhtParams) -> ([u64; 3], [u64; 3], [u64; 3]) {
    clip_counts_of(&clip_histograms(image), params)
}

/// The [`CLIP_BINS`] histograms of the first three channels [`clip_counts`] reads.
fn clip_histograms(image: &Image) -> Vec<Vec<u64>> {
    image
        .planes()
        .take(3)
        .map(|plane| astrot_stats::Histogram::new(plane, CLIP_BINS, 0.0, 1.0).map(|h| h.bins).unwrap_or_default())
        .collect()
}

/// [`clip_counts`] read off histograms measured once per frame.
fn clip_counts_of(histograms: &[Vec<u64>], params: &GhtParams) -> ([u64; 3], [u64; 3], [u64; 3]) {
    let mut below = [0u64; 3];
    let mut above = [0u64; 3];
    let mut total = [0u64; 3];
    let lp_bin = (params.lp.clamp(0.0, 1.0) * (CLIP_BINS - 1) as f32) as usize;
    let hp_bin = (params.hp.clamp(0.0, 1.0) * (CLIP_BINS - 1) as f32) as usize;
    for (channel, bins) in histograms.iter().enumerate().take(3) {
        if bins.is_empty() {
            continue;
        }
        below[channel] = bins.iter().take(lp_bin.min(bins.len())).sum();
        above[channel] = bins.iter().skip((hp_bin + 1).min(bins.len())).sum();
        total[channel] = bins.iter().sum();
    }
    (below, above, total)
}

/// `GHSDialog::onPreviewTrigger`: the frame is stretched with the dialog values and the
/// samples at or under 0 and at or over 1 are counted (`computeClippingStats`). A large frame is
/// measured on a nearest-neighbour copy of at most 2048 pixels on the long side, so the line
/// follows the sliders.
pub fn stretched_clip(image: &Image, params: &GhtParams) -> (f64, f64) {
    stretched_clip_of(crate::mdi::proxy_image(image, 2048).unwrap_or_else(|| image.clone()), params)
}

/// [`stretched_clip`] on the copy of the frame it measures.
fn stretched_clip_of(mut copy: Image, params: &GhtParams) -> (f64, f64) {
    if astrot_stretch::ght::apply_unchecked(&mut copy, params).is_err() {
        return (0.0, 0.0);
    }
    let low = crate::parx::count(copy.data(), |v| *v <= 0.0);
    let high = crate::parx::count(copy.data(), |v| *v >= 1.0);
    let n = copy.data().len().max(1) as f64;
    (low as f64 / n, high as f64 / n)
}

/// Everything the panel holds, measured on the frame and the values of the dialog.
pub fn measure(image: &Image, values: &Value, ghost: Vec<Vec<u32>>) -> PanelData {
    let params = params_from_values(values);
    let (below, above, total) = clip_counts(image, &params);
    let stretched_clip = stretched_clip(image, &params);
    PanelData { per_channel: histogram(image, BINS), ghost, curve: curve_lut(&params, BINS), below, above, total, stretched_clip }
}

/// The cache of one dialog: the histograms are measured once per revision of the frame and the
/// curve once per set of values, because the panel is drawn at every frame.
#[derive(Debug, Default)]
pub struct PanelCache {
    doc: Option<u64>,
    revision: u64,
    /// FNV-1a of the parameter values the panel depends on.
    signature: u64,
    ghost: Vec<Vec<u32>>,
    data: PanelData,
    /// What the clipping statistics read of the frame, measured once per revision: the
    /// histograms of [`clip_counts`] and the copy of [`stretched_clip`].
    clip_histograms: Vec<Vec<u64>>,
    clip_copy: Option<Image>,
    clip_sample: Option<Image>,
    /// The values the statistics were measured with at the size of the copy.
    settled_signature: u64,
    /// The measures of a new frame, worked out on a thread of their own: the frame they are
    /// of and where they arrive. The panel keeps the previous ones meanwhile.
    pending: Option<(u64, u64, std::sync::mpsc::Receiver<FrameMeasures>)>,
}

/// What the panel measures once per frame.
#[derive(Debug)]
struct FrameMeasures {
    histogram: Vec<Vec<u32>>,
    clip_histograms: Vec<Vec<u64>>,
    clip_copy: Image,
    clip_sample: Option<Image>,
}

impl FrameMeasures {
    fn of(image: &Image) -> Self {
        let clip_copy = crate::mdi::proxy_image(image, 2048).unwrap_or_else(|| image.clone());
        let clip_sample = crate::mdi::proxy_image(&clip_copy, 1024);
        Self { histogram: histogram(image, BINS), clip_histograms: clip_histograms(image), clip_copy, clip_sample }
    }
}

impl PanelCache {
    /// What the cache holds for the window: what the panel is drawn from.
    pub fn data(&self) -> &PanelData {
        &self.data
    }

    /// The signature of the values the panel reads: the same numbers give the same curve.
    fn signature(values: &Value) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for key in ["d", "b", "sp", "lp", "hp", "bp", "stretch", "colour", "clip"] {
            let text = values.get(key).map(|v| v.to_string()).unwrap_or_default();
            for byte in key.bytes().chain(text.bytes()) {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x100_0000_01b3);
            }
        }
        hash
    }

    /// Brings the cache up to date with the frame and the values, and returns what to draw.
    ///
    /// The ghost is the histogram of the frame as it was when the dialog first saw it: after an
    /// Apply the live histogram is the stretched one and the ghost is the frame it came from.
    /// With `settled` false (a slider or a marker is being dragged) the clipping share of the
    /// stretched frame is read on a smaller copy and measured again on release.
    pub fn refresh(
        &mut self,
        doc: u64,
        revision: u64,
        image: &std::sync::Arc<Image>,
        values: &Value,
        settled: bool,
        wake: Option<egui::Context>,
    ) -> &PanelData {
        let signature = Self::signature(values);
        let same_frame = self.doc == Some(doc) && self.revision == revision;
        if !same_frame {
            let arrived = match &self.pending {
                Some((d, r, rx)) if *d == doc && *r == revision => match rx.try_recv() {
                    Ok(measures) => Some(measures),
                    Err(std::sync::mpsc::TryRecvError::Empty) => return &self.data,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(FrameMeasures::of(image)),
                },
                _ => {
                    // the frame is measured on a thread of its own; the panel keeps what it shows
                    let (tx, rx) = std::sync::mpsc::channel();
                    let frame = image.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::mdi::in_background(|| FrameMeasures::of(&frame)));
                        if let Some(ctx) = wake {
                            ctx.request_repaint();
                        }
                    });
                    self.pending = Some((doc, revision, rx));
                    return &self.data;
                }
            };
            let Some(measures) = arrived else { return &self.data };
            self.pending = None;
            if self.doc != Some(doc) {
                self.ghost.clear();
            }
            self.revision = revision;
            self.doc = Some(doc);
            if self.ghost.is_empty() {
                self.ghost = measures.histogram.clone();
            }
            self.data.per_channel = measures.histogram;
            self.clip_histograms = measures.clip_histograms;
            self.clip_sample = measures.clip_sample.or_else(|| Some(measures.clip_copy.clone()));
            self.clip_copy = Some(measures.clip_copy);
            self.settled_signature = 0;
            self.signature = 0; // the statistics are measured again with the new frame
        }
        if self.signature != signature || (settled && self.settled_signature != signature) {
            let params = params_from_values(values);
            self.data.curve = curve_lut(&params, BINS);
            let (below, above, total) = clip_counts_of(&self.clip_histograms, &params);
            self.data.below = below;
            self.data.above = above;
            self.data.total = total;
            // while a slider moves the share is read on a quarter of the copy
            let copy = if settled { self.clip_copy.as_ref() } else { self.clip_sample.as_ref() };
            self.data.stretched_clip = match copy {
                Some(copy) => stretched_clip_of(copy.clone(), &params),
                None => stretched_clip(image, &params),
            };
            self.signature = signature;
            if settled {
                self.settled_signature = signature;
            }
        }
        self.data.ghost.clone_from(&self.ghost);
        &self.data
    }
}

/// The text under the histogram: the clipping statistics, one line per channel for the shadows
/// and one for the highlights, in the shape the console reports them.
pub fn statistics_text(data: &PanelData) -> String {
    let fraction = |count: u64, total: u64| if total == 0 { 0.0 } else { 100.0 * count as f64 / total as f64 };
    let names = ["R", "G", "B"];
    let channels = data.total.iter().filter(|t| **t > 0).count().clamp(1, 3);
    let mut shadows = String::from("Shadows clipped: ");
    let mut highlights = String::from("Highlights clipped: ");
    for (i, name) in names.iter().enumerate().take(channels) {
        if i > 0 {
            shadows.push_str(", ");
            highlights.push_str(", ");
        }
        let name = if channels == 1 { "L" } else { name };
        shadows.push_str(&format!("{name} {:.2}%", fraction(data.below[i], data.total[i])));
        highlights.push_str(&format!("{name} {:.2}%", fraction(data.above[i], data.total[i])));
    }
    format!("{shadows}   {highlights}")
}

/// The rectangles and the line the panel draws, in the coordinates of `rect`. Bars are
/// `(rectangle, colour)`; the ghost bars come first so the live histogram covers them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paint {
    pub bars: Vec<(Rect, Color32)>,
    pub ghost: Vec<(Rect, Color32)>,
    pub grid: Vec<(Pos2, Pos2)>,
    pub curve: Vec<Pos2>,
    pub markers: Vec<(Pos2, Pos2, Color32)>,
}

/// The colour of one channel of the histogram: the reference draws the three planes of a colour frame
/// in their own colour and a mono frame in the text colour.
fn channel_colour(channels: usize, channel: usize) -> Color32 {
    match (channels, channel) {
        (1, _) => Color32::from_gray(190),
        (_, 0) => Color32::from_rgb(220, 90, 90),
        (_, 1) => Color32::from_rgb(90, 200, 120),
        _ => Color32::from_rgb(110, 150, 235),
    }
}

/// The height fraction of a bin, linear or logarithmic (`ScriptHistogram.logScale`).
fn bar_fraction(count: u32, peak: u32, log_scale: bool) -> f32 {
    if peak == 0 {
        return 0.0;
    }
    if log_scale { (1.0 + count as f32).ln() / (1.0 + peak as f32).ln() } else { count as f32 / peak as f32 }
}

/// The colours of the marker lines: shadow protection, stretch point, highlight protection and
/// the black point of the dialog that has one.
pub const MARKER_LP: Color32 = Color32::from_rgb(90, 130, 220);
pub const MARKER_SP: Color32 = Color32::from_rgb(230, 200, 90);
pub const MARKER_HP: Color32 = Color32::from_rgb(220, 90, 90);

/// The geometry of the panel for `rect`, with the marker lines of the dialog.
pub fn layout_markers(rect: Rect, data: &PanelData, state: &PanelState, markers: &[(f32, Color32)]) -> Paint {
    let mut paint = Paint::default();
    if rect.width() <= 1.0 || rect.height() <= 1.0 || data.per_channel.is_empty() {
        return paint;
    }
    let channels = data.per_channel.len();
    // The histogram occupies the upper part and the transfer curve the whole box: the counts
    // are scaled to leave room for the line, as the widget does with its curve overlay.
    let plot = rect.shrink2(Vec2::new(2.0, 2.0));
    let peak = data.per_channel.iter().chain(&data.ghost).flat_map(|bins| bins.iter().copied()).max().unwrap_or(0);
    let _ = peak;
    // one column per pixel of the plot, each adding the bins it covers
    let cols = plot.width().max(1.0) as usize;
    let width = plot.width() / cols as f32;
    let to_columns = |counts: &Vec<u32>| -> Vec<u32> {
        let as_f: Vec<f32> = counts.iter().map(|c| *c as f32).collect();
        crate::histplot::columns(&as_f, None, (0.0, 1.0), cols).into_iter().map(|v| v.round() as u32).collect()
    };
    let live: Vec<Vec<u32>> = data.per_channel.iter().map(to_columns).collect();
    let ghost: Vec<Vec<u32>> = data.ghost.iter().map(to_columns).collect();
    let peak = live.iter().chain(&ghost).flat_map(|c| c.iter().copied()).max().unwrap_or(0);
    for (list, layers, fade) in [(&mut paint.bars, &live, false), (&mut paint.ghost, &ghost, true)] {
        for (channel, counts) in layers.iter().enumerate() {
            let colour = channel_colour(channels, channel);
            let colour = if fade { colour.gamma_multiply(0.35) } else { colour };
            for (i, count) in counts.iter().enumerate() {
                let height = bar_fraction(*count, peak, state.log_scale) * plot.height() * 0.85;
                if height <= 0.0 {
                    continue;
                }
                let x0 = plot.left() + i as f32 * width;
                let bar = Rect::from_min_max(Pos2::new(x0, plot.bottom() - height), Pos2::new(x0 + width.max(1.0), plot.bottom()));
                list.push((bar, colour));
            }
        }
    }
    if state.show_grid {
        for step in 1..4 {
            let x = plot.left() + plot.width() * step as f32 / 4.0;
            paint.grid.push((Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())));
            let y = plot.top() + plot.height() * step as f32 / 4.0;
            paint.grid.push((Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)));
        }
    }
    if state.show_curve && data.curve.len() > 1 {
        let last = (data.curve.len() - 1) as f32;
        paint.curve = data
            .curve
            .iter()
            .enumerate()
            .map(|(i, value)| {
                let x = plot.left() + plot.width() * i as f32 / last;
                let y = plot.bottom() - plot.height() * value.clamp(0.0, 1.0);
                Pos2::new(x, y)
            })
            .collect();
    }
    // The protection points and the stretch point, drawn as vertical lines.
    for (value, colour) in markers {
        let x = plot.left() + plot.width() * value.clamp(0.0, 1.0);
        paint.markers.push((Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom()), *colour));
    }
    paint
}

/// The geometry of the panel of the reference dialog: LP, SP and HP.
pub fn layout(rect: Rect, data: &PanelData, state: &PanelState, sp: f32, lp: f32, hp: f32) -> Paint {
    layout_markers(rect, data, state, &[(lp, MARKER_LP), (sp, MARKER_SP), (hp, MARKER_HP)])
}

/// The value of the input range under the pointer, clamped to [0, 1]: the stretch point a click
/// on the histogram picks.
pub fn value_at(rect: Rect, pointer: Pos2) -> f32 {
    let plot = rect.shrink2(Vec2::new(2.0, 2.0));
    if plot.width() <= 0.0 {
        return 0.0;
    }
    ((pointer.x - plot.left()) / plot.width()).clamp(0.0, 1.0)
}

/// Draws the panel and returns the stretch point the user picked on the histogram, if any.
///
/// The reference's GHS dialog keeps SP on a spin box; picking it on the histogram is the same value set
/// from the widget instead.
pub fn panel(ui: &mut egui::Ui, data: &PanelData, state: &mut PanelState, params: &GhtParams) -> Option<f32> {
    panel_markers(ui, data, state, params.sp, &[(params.lp, MARKER_LP), (params.sp, MARKER_SP), (params.hp, MARKER_HP)])
}

/// Draws the panel with an explicit list of marker lines; the dialog of the engine shares the
/// widget but not the markers of the reference rows.
pub fn panel_markers(ui: &mut egui::Ui, data: &PanelData, state: &mut PanelState, _sp: f32, markers: &[(f32, Color32)]) -> Option<f32> {
    let width = ui.available_width();
    let height = ui.available_height().clamp(MIN_HEIGHT, 260.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(2), Color32::BLACK);
    let paint = layout_markers(rect, data, state, markers);
    for (bar, colour) in &paint.ghost {
        painter.rect_filled(*bar, egui::CornerRadius::ZERO, *colour);
    }
    for (bar, colour) in &paint.bars {
        painter.rect_filled(*bar, egui::CornerRadius::ZERO, *colour);
    }
    for (a, b) in &paint.grid {
        painter.line_segment([*a, *b], Stroke::new(1.0, Color32::from_gray(48)));
    }
    if paint.curve.len() > 1 {
        painter.add(egui::Shape::line(paint.curve.clone(), Stroke::new(1.5, PALETTE.highlight)));
    }
    for (a, b, colour) in &paint.markers {
        painter.line_segment([*a, *b], Stroke::new(1.0, *colour));
    }
    let _ = state;
    if response.clicked() || response.dragged() {
        return response.interact_pointer_pos().map(|pos| value_at(rect, pos));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mono(values: &[f32]) -> Image {
        let mut image = Image::new(values.len(), 1, 1).expect("the frame");
        for (i, value) in values.iter().enumerate() {
            image.set(i, 0, 0, *value);
        }
        image
    }

    #[test]
    fn the_histogram_counts_every_sample_in_its_bin() {
        let image = mono(&[0.0, 0.5, 0.5, 1.0, 2.0, -1.0]);
        let bins = histogram(&image, 256);
        assert_eq!(bins.len(), 1, "a mono frame walks one channel");
        assert_eq!(bins[0].len(), 256);
        assert_eq!(bins[0][0], 2, "0.0 and the negative sample share the first bin");
        assert_eq!(bins[0][255], 2, "1.0 and the clipped 2.0 share the last");
        assert_eq!(bins[0][128], 2, "0.5 is the middle");
        let sum: u32 = bins[0].iter().sum();
        assert_eq!(sum, 6, "no sample is lost");
    }

    #[test]
    fn a_colour_frame_keeps_its_three_planes_apart() {
        let mut image = Image::new(2, 1, 3).expect("the frame");
        image.set(0, 0, 0, 0.25);
        image.set(1, 0, 0, 0.25);
        image.set(0, 0, 1, 0.75);
        image.set(1, 0, 1, 0.75);
        image.set(0, 0, 2, 0.5);
        image.set(1, 0, 2, 0.5);
        let bins = histogram(&image, 4);
        assert_eq!(bins.len(), 3);
        assert_eq!(bins[0][1], 2);
        assert_eq!(bins[1][2], 2);
        assert_eq!(bins[2][2], 2);
    }

    #[test]
    fn the_curve_is_the_transform_the_command_applies() {
        let values = json!({"d": 1.5, "b": 0.4, "sp": 0.3, "hp": 0.9, "stretch": "PayneNormal"});
        let params = params_from_values(&values);
        let lut = curve_lut(&params, 128);
        assert_eq!(lut.len(), 128);
        for (i, value) in lut.iter().enumerate() {
            let x = i as f32 / 127.0;
            assert!((value - evaluate_curve(&params, x)).abs() < 1e-6, "sample {i}");
        }
        assert!(lut[0] >= 0.0 && lut[127] <= 1.0 + 1e-3, "the ends stay in range");
        assert!(lut[64] > 0.0, "the curve lifts the midtones");
    }

    #[test]
    fn the_clipping_counts_follow_lp_and_hp() {
        let image = mono(&[0.0, 0.05, 0.5, 0.95, 1.0]);
        let values = json!({"lp": 0.1, "hp": 0.9});
        let params = params_from_values(&values);
        let (below, above, total) = clip_counts(&image, &params);
        assert_eq!(total[0], 5);
        assert_eq!(below[0], 2, "0.0 and 0.05 are under LP");
        assert_eq!(above[0], 2, "0.95 and 1.0 are over HP");
        let data = PanelData { total, below, above, ..PanelData::default() };
        let text = statistics_text(&data);
        assert!(text.contains("Shadows clipped: L 40.00%"), "{text}");
        assert!(text.contains("Highlights clipped: L 40.00%"), "{text}");
    }

    #[test]
    fn the_values_of_the_dialog_become_the_parameters() {
        let values = json!({
            "stretch": "Asinh", "colour": "HumanLuminance", "clip": "Rescale",
            "d": 0.7, "b": -1.2, "sp": 0.42, "lp": 0.02, "hp": 0.98, "bp": 0.03,
            "channel_red": true, "channel_green": false, "channel_blue": true,
        });
        let p = params_from_values(&values);
        assert_eq!(p.stretch, StretchType::Asinh);
        assert_eq!(p.colour, ColourModel::HumanLuminance);
        assert_eq!(p.clip, ClipMode::Rescale);
        assert!((p.d - 0.7).abs() < 1e-6 && (p.b + 1.2).abs() < 1e-6);
        assert!((p.sp - 0.42).abs() < 1e-6 && (p.hp - 0.98).abs() < 1e-6 && (p.bp - 0.03).abs() < 1e-6);
        assert!(p.channels.get(0) && !p.channels.get(1) && p.channels.get(2));
        // An empty dialog holds the reset values of the command.
        let p = params_from_values(&json!({}));
        assert_eq!(p.stretch, StretchType::PayneNormal);
        assert!((p.hp - 1.0).abs() < 1e-6);
        assert!(p.channels.all());
    }

    #[test]
    fn the_bars_rise_from_the_bottom_and_the_curve_leaves_the_corner() {
        let image = mono(&[0.25, 0.25, 0.25, 0.75]);
        let values = json!({"d": 1.0, "b": 0.5, "sp": 0.25, "hp": 1.0});
        let params = params_from_values(&values);
        let data = measure(&image, &values, Vec::new());
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 120.0));
        let paint = layout(rect, &data, &PanelState::default(), params.sp, params.lp, params.hp);
        assert!(!paint.bars.is_empty(), "the histogram is drawn");
        for (bar, _) in &paint.bars {
            assert!((bar.bottom() - (rect.bottom() - 2.0)).abs() < 1e-3, "the bars stand on the bottom");
        }
        assert_eq!(paint.grid.len(), 6, "three vertical and three horizontal lines");
        assert!(paint.curve.len() == BINS, "one point of the curve per bin");
        assert_eq!(paint.markers.len(), 3, "LP, SP and HP");
        let sp_marker = paint.markers[1].0.x;
        assert!((sp_marker - (rect.left() + 2.0 + (rect.width() - 4.0) * 0.25)).abs() < 1e-3, "SP sits at a quarter");
    }

    #[test]
    fn the_ghost_is_drawn_under_the_live_histogram() {
        let mut data =
            PanelData { per_channel: vec![vec![0; BINS]], ghost: vec![vec![0; BINS]], curve: vec![0.0; 2], ..PanelData::default() };
        data.per_channel[0][10] = 100;
        data.ghost[0][10] = 100;
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(100.0, 100.0));
        let paint = layout(rect, &data, &PanelState::default(), 0.0, 0.0, 1.0);
        assert_eq!(paint.bars.len(), 1);
        assert_eq!(paint.ghost.len(), 1);
        assert!(paint.ghost[0].1.a() < paint.bars[0].1.a(), "the ghost is fainter");
    }

    #[test]
    fn a_log_scale_shrinks_the_tallest_bar_and_lifts_the_small_ones() {
        assert!((bar_fraction(10, 10, false) - 1.0).abs() < 1e-6);
        assert!((bar_fraction(10, 10, true) - 1.0).abs() < 1e-6);
        let linear = bar_fraction(10, 1000, false);
        let log = bar_fraction(10, 1000, true);
        assert!(log > linear, "ten of a thousand is a tenth linearly and much more logarithmically");
        assert_eq!(bar_fraction(0, 0, false), 0.0, "an empty histogram has no bars");
    }

    #[test]
    fn a_click_on_the_histogram_picks_the_stretch_point() {
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(100.0, 100.0));
        assert!((value_at(rect, Pos2::new(2.0, 50.0)) - 0.0).abs() < 1e-3);
        assert!((value_at(rect, Pos2::new(98.0, 50.0)) - 1.0).abs() < 1e-3);
        assert!((value_at(rect, Pos2::new(50.0, 50.0)) - 0.5).abs() < 1e-2);
        assert_eq!(value_at(rect, Pos2::new(-40.0, 50.0)), 0.0, "a click to the left clamps");
    }

    #[test]
    fn the_switches_hide_the_grid_and_the_curve() {
        let image = mono(&[0.5]);
        let values = json!({"d": 1.0});
        let data = measure(&image, &values, Vec::new());
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(80.0, 80.0));
        let state = PanelState { log_scale: false, show_grid: false, show_curve: false };
        let paint = layout(rect, &data, &state, 0.0, 0.0, 1.0);
        assert!(paint.grid.is_empty());
        assert!(paint.curve.is_empty());
        assert!(paint.markers.len() == 3, "the protection points stay");
    }
}
