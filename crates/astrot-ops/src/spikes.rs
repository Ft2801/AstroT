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

use astrot_core::{Image, Result};
use serde::{Deserialize, Serialize};

/// Rec. 709 luminance coefficients, as the engine.
const LUMA_R: f32 = 0.2126;
const LUMA_G: f32 = 0.7152;
const LUMA_B: f32 = 0.0722;

/// The brush a star is placed with on the canvas until the user changes it, in image pixels.
pub const DEFAULT_PLACED_STAR: f32 = 20.0;

/// One detected star.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SpikeStar {
    pub x: f32,
    pub y: f32,
    pub brightness: f32,
    pub radius: f32,
    pub color: [u8; 3],
    /// Pixels of the core above each level of the Threshold slider (140, 150, ... 240).
    #[serde(default)]
    pub areas: [u32; 11],
    /// A star placed by hand on the canvas.
    #[serde(default)]
    pub manual: bool,
}

/// Complete rendering configuration (the engine `AstroSpike::Config`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpikeConfig {
    pub threshold: f32,
    pub star_amount: f32,
    pub min_star_size: f32,
    pub max_star_size: f32,
    pub quantity: f32,
    pub length: f32,
    pub global_scale: f32,
    pub angle: f32,
    pub intensity: f32,
    pub spike_width: f32,
    pub color_saturation: f32,
    pub hue_shift: f32,
    pub secondary_intensity: f32,
    pub secondary_length: f32,
    pub secondary_offset: f32,
    pub soft_flare_intensity: f32,
    pub soft_flare_size: f32,
    pub enable_halo: bool,
    pub halo_intensity: f32,
    pub halo_scale: f32,
    pub halo_width: f32,
    pub halo_blur: f32,
    pub halo_saturation: f32,
    pub enable_rainbow: bool,
    pub rainbow_spikes: bool,
    pub rainbow_intensity: f32,
    pub rainbow_frequency: f32,
    pub rainbow_length: f32,
}

impl Default for SpikeConfig {
    fn default() -> Self {
        Self {
            threshold: 100.0,
            star_amount: 100.0,
            min_star_size: 0.0,
            max_star_size: 100.0,
            quantity: 4.0,
            length: 300.0,
            global_scale: 1.0,
            angle: 45.0,
            intensity: 1.0,
            spike_width: 1.0,
            color_saturation: 1.0,
            hue_shift: 0.0,
            secondary_intensity: 0.3,
            secondary_length: 120.0,
            secondary_offset: 45.0,
            soft_flare_intensity: 0.2,
            soft_flare_size: 15.0,
            enable_halo: false,
            halo_intensity: 0.5,
            halo_scale: 5.0,
            halo_width: 1.0,
            halo_blur: 0.5,
            halo_saturation: 1.0,
            enable_rainbow: false,
            rainbow_spikes: true,
            rainbow_intensity: 0.8,
            rainbow_frequency: 1.0,
            rainbow_length: 0.8,
        }
    }
}

/// Smoothstep as in the engine sources.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The peak a star must reach for the Threshold slider, on the eight-bit scale of the image as it
/// is: from 140 (1) to 240 (100). A linear frame has no star this bright and gives none.
fn level_of(threshold: f32) -> f32 {
    140.0 + (threshold.clamp(1.0, 100.0) - 1.0) * 100.0 / 99.0
}

/// The lowest light a star core is looked for at, on the eight-bit scale.
const FLOOR: f32 = 140.0;
/// How far a star core must rise above the sky around it, on the eight-bit scale.
const CONTRAST: f32 = 30.0;

/// The levels of the Threshold slider the area of each star is counted at: 140, 150, ... 240.
const LEVELS: usize = 11;

/// The eight-bit luminance of an image as it is and the sky around each pixel, for growing the
/// core of a star.
struct Field {
    lum: Vec<f32>,
    w: usize,
    h: usize,
    blocks: Vec<f32>,
    bw: usize,
    bh: usize,
}

/// The side of the blocks the sky is measured on.
const BLOCK: usize = 96;

impl Field {
    fn new(img: &Image) -> Option<Self> {
        let (w, h, ch) = (img.width(), img.height(), img.channels());
        if w < 3 || h < 3 || ch == 0 {
            return None;
        }
        let data = img.data();
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5).floor();
        let lum: Vec<f32> = crate::parx::collect_range(w * h, |i| {
            let at = |c: usize| q(data[c.min(ch - 1) * w * h + i]);
            LUMA_R * at(0) + LUMA_G * at(1) + LUMA_B * at(2)
        });
        // The sky: the median light of each block (every third pixel).
        let (bw, bh) = (w.div_ceil(BLOCK), h.div_ceil(BLOCK));
        let blocks: Vec<f32> = crate::parx::task_range(bw * bh, |b| {
            let (x0, y0) = ((b % bw) * BLOCK, (b / bw) * BLOCK);
            let mut v: Vec<f32> = (y0..(y0 + BLOCK).min(h))
                .step_by(3)
                .flat_map(|y| (x0..(x0 + BLOCK).min(w)).step_by(3).map(move |x| (x, y)))
                .map(|(x, y)| lum[y * w + x])
                .collect();
            let mid = v.len() / 2;
            v.select_nth_unstable_by(mid, f32::total_cmp);
            v[mid]
        });
        Some(Self { lum, w, h, blocks, bw, bh })
    }

    /// The sky around pixel `i`: the median of the 3 x 3 blocks around it.
    fn sky_at(&self, i: usize) -> f32 {
        let (bx, by) = ((i % self.w) / BLOCK, (i / self.w) / BLOCK);
        let mut v: Vec<f32> = Vec::with_capacity(9);
        for y in by.saturating_sub(1)..=(by + 1).min(self.bh - 1) {
            for x in bx.saturating_sub(1)..=(bx + 1).min(self.bw - 1) {
                v.push(self.blocks[y * self.bw + x]);
            }
        }
        let mid = v.len() / 2;
        v.select_nth_unstable_by(mid, f32::total_cmp);
        v[mid]
    }

    /// The light around the star whose peak is `peak`, at its own scale: the median of a ring
    /// one and a half to three times the distance where its light stops falling (followed out
    /// along eight directions, past a burnt flat top), or the sky of the blocks when that is
    /// brighter. A small star inside a cloud sees the cloud, a large burnt star sees the sky
    /// past its glow.
    fn local_sky(&self, peak: usize) -> f32 {
        let (w, h, lum) = (self.w, self.h, &self.lum);
        let sky = self.sky_at(peak);
        let top = lum[peak];
        let (px, py) = ((peak % w) as f32, (peak / w) as f32);
        let at = |x: f32, y: f32| -> Option<f32> {
            let (xi, yi) = (x.round(), y.round());
            (xi >= 0.0 && yi >= 0.0 && xi < w as f32 && yi < h as f32).then(|| lum[yi as usize * w + xi as usize])
        };
        let mut reach: Vec<f32> = (0..8)
            .map(|k| {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (dx, dy) = (a.cos(), a.sin());
                let v = |d: f32| at(px + dx * d, py + dy * d);
                (1..400)
                    .map(|d| d as f32)
                    .find(|&d| match (v(d), v(d + 2.0)) {
                        (Some(here), Some(on)) => here <= sky || (here < top - 2.0 && here - on < (0.02 * (top - here)).max(1.0)),
                        _ => true,
                    })
                    .unwrap_or(400.0)
            })
            .collect();
        reach.sort_by(f32::total_cmp);
        let edge = reach[4].max(1.0);
        let mut ring: Vec<f32> = Vec::with_capacity(96);
        for k in 0..32 {
            let a = k as f32 * std::f32::consts::TAU / 32.0;
            for m in [1.5f32, 2.25, 3.0] {
                if let Some(v) = at(px + a.cos() * edge * m, py + a.sin() * edge * m) {
                    ring.push(v);
                }
            }
        }
        if ring.is_empty() {
            return sky;
        }
        let mid = ring.len() / 2;
        ring.select_nth_unstable_by(mid, f32::total_cmp);
        sky.max(ring[mid].min(top))
    }

    /// The brightest pixel reached climbing from `start`.
    fn climb(&self, start: usize) -> usize {
        let (w, h) = (self.w, self.h);
        let mut at = start;
        loop {
            let (x, y) = (at % w, at / w);
            let mut best = at;
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let n = ny * w + nx;
                    if self.lum[n] > self.lum[best] {
                        best = n;
                    }
                }
            }
            if best == at {
                return at;
            }
            at = best;
        }
    }

    /// Grow the core of the star whose peak is `peak` into `region`, brightest pixels first,
    /// while the light keeps going down (a neighbour clearly brighter than the darkest point
    /// reached is the slope of another star) and stays above the floor: the higher of the
    /// slider floor, a fifth of the peak, and 40 % of the way from the light around the star
    /// ([`Field::local_sky`]) to the peak, so a star inside a bright cloud ends where it rises
    /// above the cloud.
    fn grow(
        &self,
        peak: usize,
        taken: &mut [bool],
        queue: &mut std::collections::BinaryHeap<(u32, std::cmp::Reverse<usize>)>,
        region: &mut Vec<usize>,
    ) {
        let (w, h, lum) = (self.w, self.h, &self.lum);
        let top = lum[peak];
        let sky = self.local_sky(peak);
        let floor = FLOOR.max(top * 0.2).max(sky + 0.4 * (top - sky));
        let cap = 1000 + (top / 255.0 * 50_000.0) as usize;
        let mut lowest = top;
        queue.clear();
        region.clear();
        // A non-negative f32 orders as its bits.
        queue.push((top.max(0.0).to_bits(), std::cmp::Reverse(peak)));
        while let Some((_, std::cmp::Reverse(i))) = queue.pop() {
            if taken[i] || lum[i] <= floor || region.len() >= cap {
                continue;
            }
            taken[i] = true;
            region.push(i);
            lowest = lowest.min(lum[i]);
            let (x, y) = (i % w, i / w);
            let climb_limit = lowest + (lowest * 0.15).max(10.0);
            let next = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
            for n in next.into_iter().flatten() {
                if !taken[n] && lum[n] <= climb_limit {
                    queue.push((lum[n].max(0.0).to_bits(), std::cmp::Reverse(n)));
                }
            }
        }
    }
}

/// Count the area of each star at every level of the Threshold slider: the core grown from the
/// brightest pixel at its centre, the brightest stars first so the glow they share goes to the
/// brighter one. The size of a star is the area of its core above the level of the slider, so a
/// large burnt star is large and a small sharp one stays small whatever its peak. Stars placed
/// by hand keep their size.
pub fn measure_areas(img: &Image, stars: &mut [SpikeStar]) {
    let Some(field) = Field::new(img) else {
        return;
    };
    let (w, h) = (field.w, field.h);
    let mut order: Vec<usize> = (0..stars.len()).filter(|&i| !stars[i].manual).collect();
    order.sort_by(|&a, &b| crate::parx::cmp_nan_last(stars[b].brightness, stars[a].brightness).then(a.cmp(&b)));
    let mut taken = vec![false; w * h];
    let mut queue = std::collections::BinaryHeap::new();
    let mut region: Vec<usize> = Vec::new();
    for i in order {
        let s = &mut stars[i];
        s.areas = [0; LEVELS];
        let (x, y) = (s.x.round(), s.y.round());
        if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 {
            continue;
        }
        let peak = field.climb(y as usize * w + x as usize);
        if taken[peak] {
            continue;
        }
        field.grow(peak, &mut taken, &mut queue, &mut region);
        // The peak the Threshold reads, on the same eight-bit light the areas are counted on.
        s.brightness = field.lum[peak] / 255.0;
        for &p in &region {
            let l = field.lum[p];
            for (k, a) in s.areas.iter_mut().enumerate() {
                if l > FLOOR + 10.0 * k as f32 {
                    *a += 1;
                }
            }
        }
    }
}

/// The stars of the image as it is found from their cores (no stretch: a linear frame has no
/// core bright enough and gives none). Every core brighter than [`FLOOR`] is grown from its peak,
/// brightest pixels first, while the light keeps going down, so two stars touching each other
/// stay apart; it ends where it rises above the sky around it, so a star inside a bright cloud
/// stays small. Humps of clouds (little rise above the light around them), long or ragged
/// shapes and broad glows around a small top are left out. The radius is the one of the area of
/// the core; the colour is left white.
pub fn core_stars(img: &Image) -> Vec<SpikeStar> {
    let Some(field) = Field::new(img) else {
        return Vec::new();
    };
    let (w, h, lum) = (field.w, field.h, &field.lum[..]);

    // Peaks: every other pixel above the floor, climbed up to the brightest pixel near it.
    let seeds: Vec<usize> = (0..h).step_by(2).flat_map(|y| (0..w).step_by(2).map(move |x| y * w + x)).collect();
    let mut peaks: Vec<usize> =
        crate::parx::map_collect(&seeds[..], |&i| (lum[i] > FLOOR).then(|| field.climb(i))).into_iter().flatten().collect();
    peaks.sort_unstable();
    peaks.dedup();
    peaks.sort_by(|a, b| lum[*b].total_cmp(&lum[*a]).then(a.cmp(b)));

    let mut taken = vec![false; w * h];
    let mut found: Vec<SpikeStar> = Vec::new();
    // The core grows from its brightest pixels down (a non-negative f32 orders as its bits).
    let mut queue: std::collections::BinaryHeap<(u32, std::cmp::Reverse<usize>)> = std::collections::BinaryHeap::new();
    let mut region: Vec<usize> = Vec::new();
    for peak in peaks {
        if taken[peak] {
            continue;
        }
        let top = lum[peak];
        let sky = field.sky_at(peak);
        // A star stands clearly above the sky around it; a hump of a bright cloud does not.
        if top - sky < CONTRAST {
            continue;
        }
        field.grow(peak, &mut taken, &mut queue, &mut region);
        // A core of fewer than 4 pixels is a hot pixel or noise, not a star.
        if region.len() < 4 {
            continue;
        }
        let n = region.len() as f32;
        let (mut sx, mut sy, mut sl) = (0.0f64, 0.0f64, 0.0f64);
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0usize, h, 0usize);
        for &i in &region {
            let (x, y, l) = (i % w, i / w, lum[i]);
            sx += x as f64 * l as f64;
            sy += y as f64 * l as f64;
            sl += l as f64;
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
        // Shape: an elongated or ragged region is not a star (below 25 pixels the grid and a
        // close neighbour decide the shape more than the star does). An arc or a ring of the
        // glow around a brighter star has its centre outside itself, in the star it wraps.
        if region.len() >= 25 {
            let centre = (sy / sl).round() as usize * w + (sx / sl).round() as usize;
            if !region.contains(&centre) {
                continue;
            }
            let (mx, my) = (region.iter().map(|i| (i % w) as f32).sum::<f32>() / n, region.iter().map(|i| (i / w) as f32).sum::<f32>() / n);
            let (mut a, mut b, mut c) = (0.0f32, 0.0f32, 0.0f32);
            for &i in &region {
                let (dx, dy) = ((i % w) as f32 - mx, (i / w) as f32 - my);
                a += dx * dx;
                b += dy * dy;
                c += dx * dy;
            }
            let (a, b, c) = (a / n, b / n, c / n);
            let spread = ((a - b) * (a - b) + 4.0 * c * c).sqrt();
            let (major, minor) = ((a + b + spread) * 0.5, (a + b - spread) * 0.5);
            if minor > 0.0 && (major / minor).sqrt() > 1.5 {
                continue;
            }
        }
        // The light just outside the core, at the scale of the star: a star stands well above
        // it, a hump of a bright cloud barely does. Between the two only a star with a burnt core
        // as large as itself stays (a broad glow around a small top is a cloud).
        let r = (n / std::f32::consts::PI).sqrt();
        let (cx, cy) = ((sx / sl) as f32, (sy / sl) as f32);
        let (inner, outer) = (r + 2.0, 2.0 * r + 4.0);
        let reach = outer.ceil() as isize;
        let step = ((reach / 24).max(1)) as usize;
        let mut ring: Vec<f32> = Vec::new();
        for dy in (-reach..=reach).step_by(step) {
            for dx in (-reach..=reach).step_by(step) {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                let (px, py) = (cx.round() as isize + dx, cy.round() as isize + dy);
                if d >= inner && d <= outer && px >= 0 && py >= 0 && px < w as isize && py < h as isize {
                    ring.push(lum[py as usize * w + px as usize]);
                }
            }
        }
        if !ring.is_empty() {
            let mid = ring.len() / 2;
            ring.select_nth_unstable_by(mid, f32::total_cmp);
            let rise = top - ring[mid];
            if rise < CONTRAST * 0.8 {
                continue;
            }
            if rise < CONTRAST * 2.0 {
                let core = region.iter().filter(|&&i| lum[i] >= top - 8.0).count() as f32;
                if r > 4.0 * (core / std::f32::consts::PI).sqrt() + 4.0 {
                    continue;
                }
            }
        }
        let (bw, bh) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
        if bw.max(bh) / bw.min(bh) > 5.0 || (region.len() > 50 && n / (bw * bh) < 0.1) {
            continue;
        }
        found.push(SpikeStar {
            x: (sx / sl) as f32,
            y: (sy / sl) as f32,
            brightness: top / 255.0,
            radius: r.max(0.5),
            color: [255; 3],
            areas: [0; LEVELS],
            manual: false,
        });
    }

    // A small or much fainter detection against a larger star is a piece of that star.
    crate::parx::sort_stable(&mut found[..], |a, b| crate::parx::cmp_nan_last(b.radius, a.radius));
    let largest = found.iter().map(|s| s.radius).fold(0.0f32, f32::max);
    let mut places = astrot_core::near::Grid::new(24.0);
    let mut merged: Vec<SpikeStar> = Vec::with_capacity(found.len());
    for s in found {
        let part = places.any(s.x.into(), s.y.into(), f64::from(largest + s.radius) * 1.2, |i| {
            let e = &merged[i];
            let d = ((s.x - e.x).powi(2) + (s.y - e.y).powi(2)).sqrt();
            let minor = s.radius < 5.0 || s.brightness < 0.4 * e.brightness;
            d < (e.radius + s.radius) * if minor { 1.2 } else { 0.25 }
        });
        if !part {
            places.push(s.x.into(), s.y.into());
            merged.push(s);
        }
    }
    crate::parx::sort_stable(&mut merged[..], |a, b| crate::parx::cmp_nan_last(b.brightness * b.radius, a.brightness * a.radius));
    merged
}

/// The colour of each star: the light of its glow, the ring between 1.5 and 3 radii where a
/// burnt star still shows it, less the light of the sky beyond it (the median of the ring
/// between 4 and 6 radii). A star in a red cloud keeps its own colour and not the cloud's; the
/// colour keeps the brightness of the glow. Where the glow barely rises above the sky the ring
/// itself is the colour.
pub fn colour_stars(img: &Image, stars: &mut [SpikeStar]) {
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    if w == 0 || h == 0 || ch == 0 {
        return;
    }
    let data = img.data();
    let plane = w * h;
    let px = |c: usize, i: usize| data[c.min(ch - 1) * plane + i].clamp(0.0, 1.0) * 255.0;
    crate::parx::each_task(stars, |s| {
        let r = s.radius.max(2.0);
        let reach = (r * 6.0).ceil() as isize;
        let step = ((reach / 24).max(1)) as usize;
        let (mut glow, mut count) = ([0.0f32; 3], 0.0f32);
        let mut sky: [Vec<f32>; 3] = Default::default();
        for dy in (-reach..=reach).step_by(step) {
            for dx in (-reach..=reach).step_by(step) {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                let (x, y) = (s.x.round() as isize + dx, s.y.round() as isize + dy);
                if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
                    continue;
                }
                let i = y as usize * w + x as usize;
                if d >= r * 1.5 && d <= r * 3.0 {
                    for (c, a) in glow.iter_mut().enumerate() {
                        *a += px(c, i);
                    }
                    count += 1.0;
                } else if d >= r * 4.0 && d <= r * 6.0 {
                    for (c, v) in sky.iter_mut().enumerate() {
                        v.push(px(c, i));
                    }
                }
            }
        }
        if count == 0.0 {
            s.color = [255; 3];
            return;
        }
        let glow = glow.map(|v| v / count);
        let median = |v: &mut Vec<f32>| -> f32 {
            if v.is_empty() {
                return 0.0;
            }
            let mid = v.len() / 2;
            v.select_nth_unstable_by(mid, f32::total_cmp);
            v[mid]
        };
        let sky = [median(&mut sky[0]), median(&mut sky[1]), median(&mut sky[2])];
        let excess = [0, 1, 2].map(|c| (glow[c] - sky[c]).max(0.0));
        let top = excess.iter().copied().fold(0.0f32, f32::max);
        let bright = glow.iter().copied().fold(0.0f32, f32::max);
        let colour = if top >= 6.0 { excess.map(|v| v / top * bright) } else { glow };
        s.color = colour.map(|v| v.round().clamp(0.0, 255.0) as u8);
    });
}

/// How large the stars are drawn at a Threshold: their measured size at the default 100, larger
/// as the slider goes down (a more sensitive slider takes more stars and more of each).
pub fn threshold_scale(threshold: f32) -> f32 {
    1.0 + 0.75 * (100.0 - threshold.clamp(1.0, 100.0)) / 100.0
}

/// The stars of the Threshold slider: those whose peak is brighter than its level, largest light
/// first. Lowering the slider takes more stars and draws them all larger ([`threshold_scale`]). Stars placed by hand always stay, at their own size.
pub fn filter_stars(stars: &[SpikeStar], threshold: f32) -> Vec<SpikeStar> {
    let level = level_of(threshold);
    let k = threshold_scale(threshold);
    let mut out: Vec<SpikeStar> = stars
        .iter()
        .filter(|s| s.manual || s.brightness * 255.0 > level)
        .map(|s| if s.manual { *s } else { SpikeStar { radius: s.radius * k, ..*s } })
        .collect();
    crate::parx::sort_stable(&mut out[..], |a, b| {
        a.manual.cmp(&b.manual).then(crate::parx::cmp_nan_last(b.brightness * b.radius, a.brightness * a.radius))
    });
    out
}

// ---------------------------------------------------------------------------
// Colour model
// ---------------------------------------------------------------------------

/// Hue, saturation and lightness of an eight-bit colour, as Qt's `hueF`, `saturationF`,
/// `lightnessF`. Achromatic colours report hue 0 (the engine maps Qt's -1 to 0).
fn rgb_to_hsl(c: [u8; 3]) -> (f32, f32, f32) {
    let r = c[0] as f32 / 255.0;
    let g = c[1] as f32 / 255.0;
    let b = c[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

/// `QColor::fromHslF` for an opaque colour (alpha is applied separately).
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s <= 0.0 {
        return [l, l, l];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |t: f32| -> f32 {
        let mut t = t;
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)]
}

/// The engine `getStarColor`: hue rotation, 16x saturation boost, lightness floor and bounds.
fn star_color(star: &SpikeStar, hue_shift: f32, sat: f32, alpha: f32) -> ([f32; 3], f32) {
    let (h, s, l) = rgb_to_hsl(star.color);
    let new_h = ((h * 360.0 + hue_shift) % 360.0 + 360.0) % 360.0 / 360.0;
    let boosted = (s * 16.0).min(1.0);
    let (final_s, final_l) = if sat <= 1.0 {
        (boosted * sat, l.max(0.65))
    } else {
        let hyper = sat - 1.0;
        let base_l = l.max(0.65);
        (boosted + (1.0 - boosted) * hyper, base_l + (0.5 - base_l) * hyper)
    };
    (hsl_to_rgb(new_h, final_s.clamp(0.0, 1.0), final_l.clamp(0.4, 0.95)), alpha)
}

// ---------------------------------------------------------------------------
// Layer rasterisation
// ---------------------------------------------------------------------------

/// One drawing call of the spike layer, recorded so the rows of the layer are painted on every
/// core: each band of rows replays the calls that reach it in drawing order, so each pixel goes
/// through the same source-over steps as in a single pass.
#[derive(Clone, Debug)]
enum Prim {
    Radial {
        cx: f32,
        cy: f32,
        radius: f32,
        rgb: [f32; 3],
        stops: Vec<(f32, f32)>,
        opacity: f32,
    },
    Ray {
        start: (f32, f32),
        end: (f32, f32),
        half_width: f32,
        rgb: [f32; 3],
        alpha0: f32,
        stop_at: f32,
        rainbow: Option<(f32, f32)>,
        soft: f32,
    },
    Ring {
        cx: f32,
        cy: f32,
        inner: f32,
        mid: f32,
        draw_outer: f32,
        rgb: [f32; 3],
        alpha: f32,
    },
}

/// The Gaussian blur of the rays, in pixels: soft rays and not flat bars.
const RAY_BLUR: f32 = 1.5;

/// The width of the Gaussian cross-section of a ray of half width `half_width` blurred by a
/// Gaussian of `blur` pixels.
fn ray_sigma(half_width: f32, blur: f32) -> f32 {
    let sharp = (half_width * 0.58).max(0.45);
    (sharp * sharp + blur.max(0.0) * blur.max(0.0)).sqrt()
}

impl Prim {
    /// The call drawn `k` times larger (`QPainter::scale`).
    fn scaled(self, k: f32) -> Self {
        let pt = |(x, y): (f32, f32)| (x * k, y * k);
        match self {
            Prim::Radial { cx, cy, radius, rgb, stops, opacity } => {
                Prim::Radial { cx: cx * k, cy: cy * k, radius: radius * k, rgb, stops, opacity }
            }
            Prim::Ray { start, end, half_width, rgb, alpha0, stop_at, rainbow, soft } => {
                Prim::Ray { start: pt(start), end: pt(end), half_width: half_width * k, rgb, alpha0, stop_at, rainbow, soft: soft * k }
            }
            Prim::Ring { cx, cy, inner, mid, draw_outer, rgb, alpha } => {
                Prim::Ring { cx: cx * k, cy: cy * k, inner: inner * k, mid: mid * k, draw_outer: draw_outer * k, rgb, alpha }
            }
        }
    }

    /// The rows the call can touch (a pixel of margin on each side).
    fn rows(&self) -> (f32, f32) {
        let (a, b) = match self {
            Prim::Radial { cy, radius, .. } => (cy - radius, cy + radius),
            Prim::Ray { start, end, half_width, soft, .. } => {
                let pad = 3.0 * ray_sigma(*half_width, *soft) + 1.0;
                (start.1.min(end.1) - pad, start.1.max(end.1) + pad)
            }
            Prim::Ring { cy, draw_outer, .. } => (cy - draw_outer, cy + draw_outer),
        };
        (a - 1.0, b + 1.0)
    }
}

/// Straight-alpha RGBA layer in [0, 1]: the rows `top..top + h` of a frame `w` x `full_h`.
struct Layer<'a> {
    w: usize,
    top: usize,
    h: usize,
    full_h: usize,
    px: &'a mut [[f32; 4]],
}

impl Layer<'_> {
    fn draw(&mut self, prim: &Prim) {
        match prim {
            Prim::Radial { cx, cy, radius, rgb, stops, opacity } => self.radial(*cx, *cy, *radius, *rgb, stops, *opacity),
            Prim::Ray { start, end, half_width, rgb, alpha0, stop_at, rainbow, soft } => {
                self.ray(*start, *end, *half_width, *rgb, *alpha0, *stop_at, *rainbow, *soft)
            }
            Prim::Ring { cx, cy, inner, mid, draw_outer, rgb, alpha } => self.ring(*cx, *cy, *inner, *mid, *draw_outer, *rgb, *alpha),
        }
    }

    /// The frame rows of `y0..y1` inside the band.
    fn band(&self, y0: usize, y1: usize) -> std::ops::Range<usize> {
        y0.max(self.top)..y1.min(self.top + self.h).min(self.full_h)
    }

    /// Source-over one pixel with straight alpha.
    fn over(&mut self, x: usize, y: usize, rgb: [f32; 3], a: f32) {
        if a <= 0.0 || x >= self.w || y < self.top || y >= self.top + self.h {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.px[(y - self.top) * self.w + x];
        let out_a = a + p[3] * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        for c in 0..3 {
            p[c] = (rgb[c] * a + p[c] * p[3] * (1.0 - a)) / out_a;
        }
        p[3] = out_a;
    }

    /// Radial gradient disk with the engine's stops (alpha at relative radius).
    fn radial(&mut self, cx: f32, cy: f32, radius: f32, rgb: [f32; 3], stops: &[(f32, f32)], opacity: f32) {
        if radius <= 0.0 {
            return;
        }
        let x0 = ((cx - radius).floor().max(0.0)) as usize;
        let x1 = ((cx + radius).ceil() as isize).clamp(0, self.w as isize) as usize;
        let y0 = ((cy - radius).floor().max(0.0)) as usize;
        let y1 = ((cy + radius).ceil() as isize).clamp(0, self.full_h as isize) as usize;
        for y in self.band(y0, y1) {
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt() / radius;
                if d > 1.0 {
                    continue;
                }
                let mut alpha = stops[stops.len() - 1].1;
                for pair in stops.windows(2) {
                    if d >= pair[0].0 && d <= pair[1].0 {
                        let t = (d - pair[0].0) / (pair[1].0 - pair[0].0).max(1e-6);
                        alpha = pair[0].1 + (pair[1].1 - pair[0].1) * t;
                        break;
                    }
                }
                // One pixel of coverage at the rim, so the disk does not alias.
                let edge = smoothstep(radius, radius - 1.0, radius * d);
                self.over(x, y, rgb, alpha * opacity * edge);
            }
        }
    }

    /// Thick line from `start` to `end` with a linear alpha falloff and optional hue sweep.
    #[allow(clippy::too_many_arguments)]
    fn ray(
        &mut self,
        start: (f32, f32),
        end: (f32, f32),
        half_width: f32,
        rgb: [f32; 3],
        alpha0: f32,
        stop_at: f32,
        rainbow: Option<(f32, f32)>,
        soft: f32,
    ) {
        let (x0, y0) = start;
        let (x1, y1) = end;
        let (vx, vy) = (x1 - x0, y1 - y0);
        let len2 = vx * vx + vy * vy;
        if len2 <= 1e-9 {
            return;
        }
        // A Gaussian cross-section narrowing to 60 % of its width at the tip, blurred by `soft`
        // pixels: the blur spreads the same light wider, so the ray gets dimmer as it widens.
        let sigma_at = |t: f32| ray_sigma(half_width * (1.0 - 0.4 * t), soft);
        let gain_at = |t: f32| {
            let hw = half_width * (1.0 - 0.4 * t);
            ray_sigma(hw, 0.0) / ray_sigma(hw, soft)
        };
        let pad = 3.0 * sigma_at(0.0) + 1.0;
        let bx0 = ((x0.min(x1) - pad).floor().max(0.0)) as usize;
        let bx1 = ((x0.max(x1) + pad).ceil() as isize).clamp(0, self.w as isize) as usize;
        let by0 = ((y0.min(y1) - pad).floor().max(0.0)) as usize;
        let by1 = ((y0.max(y1) + pad).ceil() as isize).clamp(0, self.full_h as isize) as usize;
        for y in self.band(by0, by1) {
            for x in bx0..bx1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0);
                let cx = x0 + vx * t;
                let cy = y0 + vy * t;
                let d2 = (px - cx) * (px - cx) + (py - cy) * (py - cy);
                let sigma = sigma_at(t);
                if d2 > 9.0 * sigma * sigma {
                    continue;
                }
                let cover = gain_at(t) * (-d2 / (2.0 * sigma * sigma)).exp();
                if cover <= 1.0 / 1024.0 {
                    continue;
                }
                let fade = (1.0 - t / stop_at.max(1e-6)).max(0.0);
                if let Some((intensity, frequency)) = rainbow {
                    let hue = (t * stop_at * 360.0 * frequency) % 360.0;
                    let c = hsl_to_rgb(hue / 360.0, 0.8, 0.6);
                    let a = intensity.min(1.0) * (1.0 - t * stop_at);
                    self.over(x, y, c, a * cover);
                } else {
                    self.over(x, y, rgb, alpha0 * fade * cover);
                }
            }
        }
    }

    /// Ring with a linear radial alpha profile, `drawOuter` being the outer edge.
    #[allow(clippy::too_many_arguments)]
    fn ring(&mut self, cx: f32, cy: f32, inner: f32, mid: f32, draw_outer: f32, rgb: [f32; 3], alpha: f32) {
        if draw_outer <= 0.0 {
            return;
        }
        let x0 = ((cx - draw_outer).floor().max(0.0)) as usize;
        let x1 = ((cx + draw_outer).ceil() as isize).clamp(0, self.w as isize) as usize;
        let y0 = ((cy - draw_outer).floor().max(0.0)) as usize;
        let y1 = ((cy + draw_outer).ceil() as isize).clamp(0, self.full_h as isize) as usize;
        for y in self.band(y0, y1) {
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let a = if d <= inner || d >= draw_outer {
                    0.0
                } else if d < mid {
                    alpha * (d - inner) / (mid - inner).max(1e-6)
                } else {
                    alpha * (draw_outer - d) / (draw_outer - mid).max(1e-6)
                };
                if a > 0.0 {
                    self.over(x, y, rgb, a);
                }
            }
        }
    }
}

/// `cv::GaussianBlur(..., Size(3, 3), 1.0, 1.0)` on the four channels of a `w` x `h` layer.
fn blur3(px: &mut [[f32; 4]], w: usize, h: usize) {
    let k = [0.27406862f32, 0.45186276, 0.27406862];
    let tap = |acc: &mut [f32; 4], s: &[f32; 4], kv: f32| {
        for c in 0..4 {
            acc[c] += s[c] * kv;
        }
    };
    let mut tmp = vec![[0.0f32; 4]; w * h];
    {
        let src = &*px;
        crate::parx::chunks_mut_enum(&mut tmp[..], w, |y, row_out| {
            for (x, out) in row_out.iter_mut().enumerate() {
                let mut acc = [0.0f32; 4];
                for (i, kv) in k.iter().enumerate() {
                    let sx = (x as isize + i as isize - 1).clamp(0, w as isize - 1) as usize;
                    tap(&mut acc, &src[y * w + sx], *kv);
                }
                *out = acc;
            }
        });
    }
    let tmp = &tmp;
    crate::parx::chunks_mut_enum(px, w, |y, row_out| {
        for (x, out) in row_out.iter_mut().enumerate() {
            let mut acc = [0.0f32; 4];
            for (i, kv) in k.iter().enumerate() {
                let sy = (y as isize + i as isize - 1).clamp(0, h as isize - 1) as usize;
                tap(&mut acc, &tmp[sy * w + x], *kv);
            }
            *out = acc;
        }
    });
}

/// The drawing calls of the spikes of `stars` in frame pixels, and the number of stars drawn.
fn spike_prims(stars: &[SpikeStar], cfg: &SpikeConfig) -> (Vec<Prim>, usize) {
    let mut prims: Vec<Prim> = Vec::new();
    let detected = stars.iter().filter(|s| !s.manual).count();
    let limit = (detected as f32 * cfg.star_amount / 100.0) as usize;
    let deg_to_rad = std::f32::consts::PI / 180.0;
    let angle_rad = cfg.angle * deg_to_rad;
    let sec_angle_rad = (cfg.angle + cfg.secondary_offset) * deg_to_rad;
    let mut drawn = 0usize;

    let mut index = 0usize;
    for star in stars {
        // Star Amount keeps the first stars found; a star placed by hand is always drawn.
        if !star.manual {
            index += 1;
            if index > limit {
                continue;
            }
        }
        if star.radius < cfg.min_star_size || star.radius > cfg.max_star_size {
            continue;
        }
        drawn += 1;
        let (sx, sy) = (star.x, star.y);

        // Artificial core.
        let core_r = star.radius * cfg.global_scale;
        if core_r >= 1.0 {
            let (c, a) = star_color(star, cfg.hue_shift, cfg.color_saturation, cfg.intensity);
            prims.push(Prim::Radial { cx: sx, cy: sy, radius: core_r, rgb: c, stops: vec![(0.0, a), (1.0, 0.0)], opacity: 1.0 });
        }

        // Soft flare: the four-stop white sprite, drawn with `opacity`.
        if cfg.soft_flare_intensity > 0.0 {
            let glow_r = (star.radius * cfg.soft_flare_size * 0.4 + star.radius * 2.0) * 1.0;
            if glow_r > 2.0 {
                let opacity = (cfg.soft_flare_intensity * 0.8 * star.brightness).min(1.0);
                prims.push(Prim::Radial {
                    cx: sx,
                    cy: sy,
                    radius: glow_r,
                    rgb: [1.0, 1.0, 1.0],
                    stops: vec![(0.0, 1.0), (0.2, 100.0 / 255.0), (0.6, 15.0 / 255.0), (1.0, 0.0)],
                    opacity,
                });
            }
        }

        let radius_factor = star.radius.powf(1.2);
        let base_len = radius_factor * (cfg.length / 40.0) * cfg.global_scale;
        let thick = (star.radius * cfg.spike_width * 0.15 * cfg.global_scale).max(0.5);
        if base_len < 2.0 {
            continue;
        }

        let (color, color_a) = star_color(star, cfg.hue_shift, cfg.color_saturation, cfg.intensity);
        let (sec_color, sec_a) = star_color(star, cfg.hue_shift, cfg.color_saturation, cfg.secondary_intensity);

        // Primary rays.
        if cfg.intensity > 0.0 {
            let rainbow_str = if cfg.enable_rainbow && cfg.rainbow_spikes { cfg.rainbow_intensity } else { 0.0 };
            let spikes = (cfg.quantity as i32).max(2);
            for i in 0..spikes {
                let theta = angle_rad + (i as f32 * std::f32::consts::PI * 2.0 / spikes as f32);
                let (dx, dy) = (theta.cos(), theta.sin());
                let start = (sx + dx * 1.5, sy + dy * 1.5);
                let end = (sx + dx * base_len, sy + dy * base_len);
                let base_alpha = if rainbow_str > 0.0 { color_a * 0.4 } else { color_a };
                prims.push(Prim::Ray {
                    start,
                    end,
                    half_width: thick * 0.5,
                    rgb: color,
                    alpha0: base_alpha,
                    stop_at: 1.0,
                    rainbow: None,
                    soft: RAY_BLUR,
                });
                if rainbow_str > 0.0 {
                    let strength = (cfg.intensity * rainbow_str * 2.0).min(1.0);
                    prims.push(Prim::Ray {
                        start,
                        end,
                        half_width: thick * 0.5,
                        rgb: color,
                        alpha0: 0.0,
                        stop_at: cfg.rainbow_length,
                        rainbow: Some((strength, cfg.rainbow_frequency)),
                        soft: RAY_BLUR,
                    });
                }
            }
        }

        // Secondary rays.
        if cfg.secondary_intensity > 0.0 {
            let sec_len = base_len * (cfg.secondary_length / cfg.length.max(1e-6));
            let spikes = (cfg.quantity as i32).max(2);
            for i in 0..spikes {
                let theta = sec_angle_rad + (i as f32 * std::f32::consts::PI * 2.0 / spikes as f32);
                let (dx, dy) = (theta.cos(), theta.sin());
                let start = (sx + dx * 2.0, sy + dy * 2.0);
                let end = (sx + dx * sec_len, sy + dy * sec_len);
                prims.push(Prim::Ray {
                    start,
                    end,
                    half_width: thick * 0.3,
                    rgb: sec_color,
                    alpha0: sec_a,
                    stop_at: 1.0,
                    rainbow: None,
                    soft: RAY_BLUR,
                });
            }
        }

        // Halo ring.
        if cfg.enable_halo && cfg.halo_intensity > 0.0 {
            let class_score = star.radius * star.brightness;
            let intensity_weight = (class_score / 10.0).min(1.0).powi(2);
            if intensity_weight > 0.01 {
                let halo_int = cfg.halo_intensity * intensity_weight;
                let (halo_color, halo_a) = star_color(star, cfg.hue_shift, cfg.halo_saturation, halo_int);
                let r_halo = star.radius * cfg.halo_scale;
                if r_halo > 0.5 {
                    let blur_expand = cfg.halo_blur * 20.0;
                    let rel_width = r_halo * (cfg.halo_width * 0.15);
                    let inner = (r_halo - rel_width * 0.5).max(0.0);
                    let outer = r_halo + rel_width * 0.5;
                    let draw_outer = outer + blur_expand;
                    let mid = (inner + outer) * 0.5;
                    prims.push(Prim::Ring { cx: sx, cy: sy, inner, mid, draw_outer, rgb: halo_color, alpha: halo_a });
                }
            }
        }
    }
    (prims, drawn)
}

/// The rows of the layer one band of the parallel painting takes.
const BAND: usize = 16;

/// Paint `prims` on a layer, soften it by one pixel and screen it over the image in floating
/// point. Only the pixels the layer reaches change; a mono image takes the luminance of the light.
fn paint(prims: &[Prim], img: &mut Image) {
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    if prims.is_empty() || w == 0 || h == 0 {
        return;
    }
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for p in prims {
        let (a, b) = p.rows();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    let top = (lo.floor() - 2.0).max(0.0).min(h as f32) as usize;
    let bottom = ((hi.ceil() + 2.0).max(0.0) as usize).min(h);
    if top >= bottom {
        return;
    }
    let rows = bottom - top;
    let mut px = vec![[0.0f32; 4]; w * rows];
    crate::parx::chunks_mut_enum(&mut px[..], w * BAND, |b, chunk| {
        let band_top = top + b * BAND;
        let band_rows = chunk.len() / w;
        let mut layer = Layer { w, top: band_top, h: band_rows, full_h: h, px: chunk };
        let (y0, y1) = (band_top as f32, (band_top + band_rows) as f32);
        for prim in prims {
            let (a, b) = prim.rows();
            if b >= y0 && a <= y1 {
                layer.draw(prim);
            }
        }
    });
    blur3(&mut px, w, rows);

    let plane = w * h;
    let span = top * w..bottom * w;
    let data = img.data_mut();
    let screen = |d: &mut f32, s: f32, a: f32| {
        if a > 0.0 && s > 0.0 {
            *d += a.min(1.0) * s.min(1.0) * (1.0 - *d).max(0.0);
        }
    };
    if ch >= 3 {
        for c in 0..3 {
            let slice = &mut data[c * plane..(c + 1) * plane][span.clone()];
            crate::parx::each_mut_enum(slice, |i, d| {
                let p = &px[i];
                screen(d, p[c], p[3]);
            });
        }
    } else if ch >= 1 {
        crate::parx::each_mut_enum(&mut data[span], |i, d| {
            let p = &px[i];
            screen(d, LUMA_R * p[0] + LUMA_G * p[1] + LUMA_B * p[2], p[3]);
        });
    }
}

/// Draw the spikes of `stars` on the image.
pub fn render_spikes(img: &mut Image, stars: &[SpikeStar], cfg: &SpikeConfig) -> usize {
    render_spikes_scaled(img, stars, cfg, 1.0)
}

/// Draw the spikes of `stars`, measured on the full frame, on an image `scale` times its size
/// (the preview proxy).
pub fn render_spikes_scaled(img: &mut Image, stars: &[SpikeStar], cfg: &SpikeConfig, scale: f32) -> usize {
    let (prims, drawn) = spike_prims(stars, cfg);
    let prims: Vec<Prim> = if scale == 1.0 { prims } else { prims.into_iter().map(|p| p.scaled(scale)).collect() };
    paint(&prims, img);
    drawn
}

/// Filter the `detected` stars, apply the canvas edits and draw.
pub fn apply_with_edits(
    img: &mut Image,
    cfg: &SpikeConfig,
    detected: &[SpikeStar],
    add: &[(f32, f32, f32)],
    erase: &[(f32, f32)],
    erase_radius: f32,
) -> Result<usize> {
    let stars = edit_stars(img, filter_stars(detected, cfg.threshold), add, erase, erase_radius);
    if stars.is_empty() {
        return Ok(0);
    }
    Ok(render_spikes(img, &stars, cfg))
}

/// The stars of the canvas: the detected ones minus those under an eraser stroke, plus the stars
/// placed by hand. A placed star is measured inside its brush: its size, light and colour come
/// from the star under the brush, an empty spot gives a small white star of a fifth of the brush.
pub fn edit_stars(
    img: &Image,
    mut stars: Vec<SpikeStar>,
    add: &[(f32, f32, f32)],
    erase: &[(f32, f32)],
    erase_radius: f32,
) -> Vec<SpikeStar> {
    if !erase.is_empty() {
        let r = erase_radius.max(0.0);
        stars.retain(|s| !erase.iter().any(|&(x, y)| ((s.x - x).powi(2) + (s.y - y).powi(2)).sqrt() <= r));
    }
    if add.is_empty() {
        return stars;
    }
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let pixel = |x: usize, y: usize| -> [f32; 3] {
        let s = |c: usize| img.get(x, y, c.min(ch.saturating_sub(1))).unwrap_or(0.0).clamp(0.0, 1.0);
        if ch >= 3 { [s(0), s(1), s(2)] } else { [s(0); 3] }
    };
    let luma = |p: [f32; 3]| LUMA_R * p[0] + LUMA_G * p[1] + LUMA_B * p[2];
    for &(x, y, size) in add {
        if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 {
            continue;
        }
        let brush = size.clamp(1.0, 200.0);
        // The sky: the median of sixteen points just outside the brush.
        let mut sky: Vec<[f32; 3]> = (0..16)
            .filter_map(|k| {
                let a = k as f32 * std::f32::consts::PI / 8.0;
                let (px, py) = (x + a.cos() * brush * 1.2, y + a.sin() * brush * 1.2);
                (px >= 0.0 && py >= 0.0 && px < w as f32 && py < h as f32).then(|| pixel(px as usize, py as usize))
            })
            .collect();
        sky.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)));
        let sky = sky.get(sky.len() / 2).copied().unwrap_or([0.0; 3]);
        let bg = luma(sky);
        let r = brush.ceil() as usize;
        let (px0, px1) = ((x as usize).saturating_sub(r), (x as usize + r).min(w - 1));
        let (py0, py1) = ((y as usize).saturating_sub(r), (y as usize + r).min(h - 1));
        let mut inside = Vec::new();
        for py in py0..=py1 {
            for px in px0..=px1 {
                if (px as f32 - x).powi(2) + (py as f32 - y).powi(2) <= brush * brush {
                    inside.push(pixel(px, py));
                }
            }
        }
        let peak = inside.iter().map(|p| luma(*p)).fold(bg, f32::max);
        let signal = peak - bg;
        let (radius, brightness, color) = if signal < 0.03 {
            (brush * 0.2, 0.3, [255u8; 3])
        } else {
            let half = bg + signal * 0.5;
            let area = inside.iter().filter(|p| luma(**p) >= half).count() as f32;
            let mut acc = [0.0f32; 3];
            for p in inside.iter().filter(|p| luma(**p) >= bg + signal * 0.05 && p[0].max(p[1]).max(p[2]) < 0.98) {
                let wgt = luma(*p) - bg;
                for c in 0..3 {
                    acc[c] += (p[c] - sky[c]).max(0.0) * wgt;
                }
            }
            let top = acc[0].max(acc[1]).max(acc[2]);
            let color = if top > 0.0 { acc.map(|v| (v / top * 255.0) as u8) } else { [255u8; 3] };
            ((area / std::f32::consts::PI).sqrt().max(brush * 0.2), (signal / (1.0 - bg).max(1e-3)).clamp(0.3, 1.0), color)
        };
        stars.push(SpikeStar { x, y, brightness, radius: radius.max(0.5), color, areas: [0; 11], manual: true });
    }
    stars
}

#[cfg(test)]
mod tests {
    use super::*;

    fn star_field(w: usize, h: usize) -> Image {
        let mut img = Image::new(w, h, 3).unwrap_or_else(|_| Image::filled(1, 1, 3, 0.0).unwrap_or_else(|_| unreachable!()));
        for y in 0..h {
            for x in 0..w {
                let mut v = 0.02;
                for (cx, cy, amp, s) in [(20.0f32, 20.0f32, 1.0f32, 1.6f32), (60.0, 40.0, 0.7, 2.0), (40.0, 8.0, 0.5, 1.2)] {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    v += amp * (-(dx * dx + dy * dy) / (2.0 * s * s)).exp();
                }
                let v = v.clamp(0.0, 1.0);
                let _ = img.set(x, y, 0, v);
                let _ = img.set(x, y, 1, v * 0.9);
                let _ = img.set(x, y, 2, v * 0.8);
            }
        }
        img
    }

    /// The stars of [`star_field`] as the detection gives them.
    fn field_stars() -> Vec<SpikeStar> {
        let s = |x: f32, y: f32, brightness: f32, radius: f32| SpikeStar {
            x,
            y,
            brightness,
            radius,
            color: [255, 230, 204],
            areas: [0; 11],
            manual: false,
        };
        vec![s(20.0, 20.0, 1.0, 3.0), s(60.0, 40.0, 0.72, 3.0), s(40.0, 8.0, 0.52, 2.0)]
    }

    #[test]
    fn threshold_filter_maps_the_slider() {
        let stars = field_stars();
        // The third star peaks below 140 of 255.
        assert_eq!(filter_stars(&stars, 1.0).len(), 2);
        let low = [SpikeStar { brightness: 150.0 / 255.0, ..stars[1] }, stars[0]];
        assert_eq!(filter_stars(&low, 1.0).len(), 2);
        let top = filter_stars(&low, 100.0);
        assert_eq!(top.len(), 1);
        // The default keeps the measured size; a lower threshold draws the same star larger.
        assert_eq!(top[0], stars[0]);
        assert!(filter_stars(&stars, 40.0)[0].radius > stars[0].radius);
        let placed = SpikeStar { brightness: 0.1, manual: true, ..stars[2] };
        assert_eq!(filter_stars(&[placed], 100.0), vec![placed]);
    }

    #[test]
    fn rendering_leaves_untouched_pixels_and_is_deterministic() {
        let mut a = star_field(80, 60);
        let cfg = SpikeConfig::default();
        let stars = filter_stars(&field_stars(), cfg.threshold);
        assert!(!stars.is_empty());
        let drawn = render_spikes(&mut a, &stars, &cfg);
        assert_eq!(drawn, stars.len());
        let mut b = star_field(80, 60);
        let stars_b = filter_stars(&field_stars(), cfg.threshold);
        let _ = render_spikes(&mut b, &stars_b, &cfg);
        assert_eq!(a.data(), b.data());
        // A corner far from every star keeps its original brightness.
        let corner = a.get(2, 58, 0).unwrap_or(-1.0);
        assert!((corner - 0.02).abs() < 0.01, "corner {corner}");
        // The spike layer brightens pixels along the 45 degree ray of the brightest star.
        let s = stars[0];
        let px = (s.x + 3.0) as usize;
        let py = (s.y + 3.0) as usize;
        assert!(a.get(px, py, 0).unwrap_or(0.0) > 0.05, "ray pixel {}", a.get(px, py, 0).unwrap_or(-1.0));
    }

    #[test]
    fn quantity_and_intensity_change_the_output() {
        let base = star_field(80, 60);
        let stars = field_stars();
        assert!(!stars.is_empty());
        let mut four = base.clone();
        let mut cfg4 = SpikeConfig { soft_flare_intensity: 0.0, secondary_intensity: 0.0, ..SpikeConfig::default() };
        cfg4.quantity = 4.0;
        let _ = render_spikes(&mut four, &stars, &cfg4);
        let mut eight = base.clone();
        let mut cfg8 = cfg4.clone();
        cfg8.quantity = 8.0;
        let _ = render_spikes(&mut eight, &stars, &cfg8);
        assert_ne!(four.data(), eight.data());
        // With every effect off the layer is empty and no pixel changes.
        let mut none = base.clone();
        let mut cfg0 = cfg4;
        cfg0.intensity = 0.0;
        cfg0.color_saturation = 1.0;
        let _ = render_spikes(&mut none, &stars, &cfg0);
        assert_eq!(none.data(), base.data());
    }

    /// The canvas of the dialog: a hand-placed star is drawn even where nothing was detected, and
    /// the eraser removes the detected stars inside its radius.
    #[test]
    fn hand_placed_stars_are_drawn_and_the_eraser_removes_the_detected_ones() {
        let cfg = SpikeConfig { threshold: 20.0, ..SpikeConfig::default() };
        let base = star_field(80, 60);
        let all = [field_stars()[0], SpikeStar { x: 60.0, y: 40.0, brightness: 0.9, ..field_stars()[0] }];
        let detected = filter_stars(&all, cfg.threshold);
        assert_eq!(detected.len(), 2);
        // Erasing over the first star leaves the others untouched.
        let mut erased = base.clone();
        let first = detected[0];
        let drawn = apply_with_edits(&mut erased, &cfg, &all, &[], &[(first.x, first.y)], 6.0).expect("the erased render");
        assert_eq!(drawn, detected.len() - 1, "only the erased star is dropped");
        // A star placed in the dark corner draws a sprite where detection found nothing.
        let mut placed = Image::filled(80, 60, 3, 0.02).unwrap_or_else(|_| unreachable!());
        let none = apply_with_edits(&mut placed, &SpikeConfig::default(), &[], &[], &[], 0.0).expect("no star");
        assert_eq!(none, 0);
        let drawn = apply_with_edits(&mut placed, &SpikeConfig::default(), &[], &[(40.0, 30.0, DEFAULT_PLACED_STAR)], &[], 0.0)
            .expect("the placed star");
        assert_eq!(drawn, 1);
        assert!(placed.get(46, 36, 0).unwrap_or(0.0) > 0.05, "the sprite is drawn along the ray");
        // A click outside the frame is ignored instead of panicking.
        let empty = apply_with_edits(&mut placed, &SpikeConfig::default(), &[], &[(400.0, 400.0, 2.0)], &[], 0.0);
        assert!(empty.is_ok());
    }

    #[test]
    fn mono_images_stay_mono() {
        let mut img = Image::new(64, 64, 1).unwrap_or_else(|_| Image::filled(1, 1, 1, 0.0).unwrap_or_else(|_| unreachable!()));
        for y in 0..64 {
            for x in 0..64 {
                let dx = x as f32 - 32.0;
                let dy = y as f32 - 32.0;
                let _ = img.set(x, y, 0, (-(dx * dx + dy * dy) / 8.0).exp());
            }
        }
        let stars = [SpikeStar { x: 32.0, y: 32.0, brightness: 1.0, radius: 3.0, color: [255; 3], areas: [0; 11], manual: false }];
        let _ = render_spikes(&mut img, &stars, &SpikeConfig::default());
        for &v in img.data() {
            assert!(v.is_finite() && (0.0..=1.0).contains(&v));
        }
    }

    /// The pixels the spikes do not reach keep their exact floating-point value (nothing is
    /// rounded to eight bits), and a mono frame stays mono.
    #[test]
    fn untouched_pixels_keep_their_exact_value() {
        let mut img = star_field(80, 60);
        let _ = img.set(78, 2, 0, 0.123_456_7);
        let cfg = SpikeConfig { soft_flare_intensity: 0.0, ..SpikeConfig::default() };
        let stars = filter_stars(&field_stars(), cfg.threshold);
        render_spikes(&mut img, &stars, &cfg);
        assert_eq!(img.get(78, 2, 0), Some(0.123_456_7));
        let mut mono = Image::filled(64, 64, 1, 0.011).unwrap_or_else(|_| unreachable!());
        let star = SpikeStar { x: 32.0, y: 32.0, brightness: 1.0, radius: 2.0, color: [255; 3], areas: [0; 11], manual: false };
        render_spikes(&mut mono, &[star], &cfg);
        assert_eq!(mono.channels(), 1);
        assert_eq!(mono.get(20, 1, 0), Some(0.011));
        assert!(mono.get(32 + 8, 32 + 8, 0).unwrap_or(0.0) > 0.05, "the ray lights the mono frame");
    }

    /// A star placed on an empty spot is a small white star a fifth of the brush; placed on a real
    /// star it takes its size and colour.
    #[test]
    fn placed_stars_are_measured_under_the_brush() {
        let empty = Image::filled(100, 100, 3, 0.2).unwrap_or_else(|_| unreachable!());
        let placed = edit_stars(&empty, Vec::new(), &[(50.0, 50.0, 20.0)], &[], 20.0);
        assert_eq!(placed.len(), 1);
        assert!(placed[0].manual && (placed[0].radius - 4.0).abs() < 1e-3, "{placed:?}");
        let mut img = Image::filled(100, 100, 3, 0.2).unwrap_or_else(|_| unreachable!());
        for y in 0..100 {
            for x in 0..100 {
                let g = 0.7 * (-((x as f32 - 50.0).powi(2) + (y as f32 - 50.0).powi(2)) / 32.0).exp();
                let _ = img.set(x, y, 0, 0.2 + g * 0.5);
                let _ = img.set(x, y, 1, 0.2 + g * 0.7);
                let _ = img.set(x, y, 2, 0.2 + g);
            }
        }
        let placed = edit_stars(&img, Vec::new(), &[(50.0, 50.0, 20.0)], &[], 20.0);
        assert!(placed[0].radius > 4.0 && placed[0].color[2] > placed[0].color[0], "{placed:?}");
    }
}
