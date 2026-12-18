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

use std::io::{Read, Write};

use super::ap::{ApRecord, MppAps};
use super::config::MppConfig;
use super::config::{MppAlignMode, MppAviBayer, MppDebayer, MppStackMethod};
use super::driver::MppRun;
use super::shift::MppShifts;

pub const SIDECAR_MAGIC: &[u8; 8] = b"SIRILMPP";
pub const SIDECAR_VERSION: u32 = 16;

fn put_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn put_bool(buf: &mut Vec<u8>, v: bool) {
    // C bool: 1 byte with 7 bytes of alignment padding before the next
    // aligned member; the writer emits them per-field here.
    buf.push(if v { 1 } else { 0 });
}
fn put_pad(buf: &mut Vec<u8>, n: usize) {
    buf.resize(buf.len() + n, 0);
}
fn put_f64(buf: &mut Vec<u8>, v: f64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn align4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}
fn align8(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(8) {
        buf.push(0);
    }
}

/// mpp_config_t raw struct layout, version 16 (drizzle fields removed,
/// drizzle_scale renamed output_scale). Offsets follow 64-bit C rules.
pub fn write_config(buf: &mut Vec<u8>, c: &MppConfig) {
    align8(buf);
    put_i32(buf, c.frames_gauss_width);
    put_i32(buf, c.align_frames_sampling_stride);
    put_f64(buf, c.rank_laplacian_alpha);
    put_bool(buf, c.rank_float_precision);
    put_bool(buf, c.frames_normalization);
    put_pad(buf, 2);
    put_i32(buf, c.frames_normalization_threshold);
    put_i32(buf, c.bitdepth);
    put_i32(buf, c.align_frames_mode as i32);
    put_i32(buf, c.align_frames_search_width);
    put_pad(buf, 4); // the C struct pads here to 8-align the double (offset 40)
    put_f64(buf, c.align_frames_rectangle_scale_factor);
    put_i32(buf, c.align_frames_border_width);
    put_i32(buf, c.align_frames_rectangle_stride);
    put_i32(buf, c.align_frames_rectangle_black_threshold);
    put_pad(buf, 4); // pad to 8-align the double (offset 64)
    put_f64(buf, c.align_frames_rectangle_min_fraction);
    put_i32(buf, c.align_frames_average_frame_percent);
    put_bool(buf, c.align_frames_fast_changing_object);
    put_pad(buf, 3);
    put_i32(buf, c.align_frames_best_frames_window_extension);
    put_bool(buf, c.align_frames_seed_from_regdata);
    put_pad(buf, 3);
    put_i32(buf, c.alignment_points_half_box_width);
    put_i32(buf, c.alignment_points_search_width);
    put_i32(buf, c.alignment_points_brightness_threshold);
    put_i32(buf, c.alignment_points_contrast_threshold);
    put_f64(buf, c.alignment_points_structure_threshold);
    put_f64(buf, c.alignment_points_dim_fraction_threshold);
    put_bool(buf, c.alignment_points_local_search_subpixel);
    put_pad(buf, 3);
    put_i32(buf, c.alignment_points_frame_percent);
    put_i32(buf, c.alignment_points_frame_number);
    put_i32(buf, c.stack_frame_percent);
    put_i32(buf, c.stack_frame_number);
    put_i32(buf, c.alignment_points_rank_pixel_stride);
    put_bool(buf, c.alignment_points_de_warp);
    put_pad(buf, 7);
    put_f64(buf, c.alignment_points_penalty_factor);
    put_f64(buf, c.stack_frames_background_fraction);
    put_f64(buf, c.stack_frames_background_blend_threshold);
    put_i32(buf, c.stack_frames_background_patch_size);
    put_bool(buf, c.stack_skip_failed_aps);
    put_bool(buf, c.output_32bit);
    put_pad(buf, 2); // pad to 8-align the double (offset 184)
    put_f64(buf, c.output_scale);
    put_bool(buf, c.alignment_points_zero_mean);
    put_bool(buf, c.alignment_points_refine_reference);
    put_pad(buf, 2); // pad to 4-align the int (offset 196)
    put_i32(buf, c.alignment_points_reference_frames);
    put_f64(buf, c.alignment_points_smooth_radius);
    put_i32(buf, c.alignment_points_step);
    put_i32(buf, c.stack_method as i32);
    put_i32(buf, c.debayer_method.plan_value());
    put_i32(buf, c.avi_bayer_pattern as i32);
    align8(buf);
}

struct Cursor<'a> {
    d: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.d.len() {
            return Err("sidecar: truncated".into());
        }
        let s = &self.d[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn pad(&mut self, n: usize) -> Result<(), String> {
        self.take(n).map(|_| ())
    }
    fn align8(&mut self) -> Result<(), String> {
        let pad = (8 - self.pos % 8) % 8;
        self.pad(pad)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn i32(&mut self) -> Result<i32, String> {
        let &[a, b, c, d] = self.take(4)? else {
            return Err("sidecar: truncated".into());
        };
        Ok(i32::from_le_bytes([a, b, c, d]))
    }
    fn u32(&mut self) -> Result<u32, String> {
        let &[a, b, c, d] = self.take(4)? else {
            return Err("sidecar: truncated".into());
        };
        Ok(u32::from_le_bytes([a, b, c, d]))
    }
    fn f64(&mut self) -> Result<f64, String> {
        let &[a, b, c, d, e, f, g, h] = self.take(8)? else {
            return Err("sidecar: truncated".into());
        };
        Ok(f64::from_le_bytes([a, b, c, d, e, f, g, h]))
    }
    fn bool_(&mut self) -> Result<bool, String> {
        Ok(self.u8()? != 0)
    }
}

fn read_config(cur: &mut Cursor) -> Result<MppConfig, String> {
    let mut c = MppConfig::default();
    cur.align8()?;
    c.frames_gauss_width = cur.i32()?;
    c.align_frames_sampling_stride = cur.i32()?;
    c.rank_laplacian_alpha = cur.f64()?;
    c.rank_float_precision = cur.bool_()?;
    c.frames_normalization = cur.bool_()?;
    cur.pad(2)?;
    c.frames_normalization_threshold = cur.i32()?;
    c.bitdepth = cur.i32()?;
    c.align_frames_mode = match cur.i32()? {
        1 => MppAlignMode::Planet,
        _ => MppAlignMode::Surface,
    };
    c.align_frames_search_width = cur.i32()?;
    cur.pad(4)?;
    c.align_frames_rectangle_scale_factor = cur.f64()?;
    // Versions up to 1.0.4 wrote this field four bytes earlier: what is read here is then not a
    // factor at all, and every field after it would be wrong too.
    if !(0.01..=1000.0).contains(&c.align_frames_rectangle_scale_factor) {
        return Err("the sidecar was written with an older layout: register the sequence again".into());
    }
    c.align_frames_border_width = cur.i32()?;
    c.align_frames_rectangle_stride = cur.i32()?;
    c.align_frames_rectangle_black_threshold = cur.i32()?;
    cur.pad(4)?;
    c.align_frames_rectangle_min_fraction = cur.f64()?;
    c.align_frames_average_frame_percent = cur.i32()?;
    c.align_frames_fast_changing_object = cur.bool_()?;
    cur.pad(3)?;
    c.align_frames_best_frames_window_extension = cur.i32()?;
    c.align_frames_seed_from_regdata = cur.bool_()?;
    cur.pad(3)?;
    c.alignment_points_half_box_width = cur.i32()?;
    c.alignment_points_search_width = cur.i32()?;
    c.alignment_points_brightness_threshold = cur.i32()?;
    c.alignment_points_contrast_threshold = cur.i32()?;
    c.alignment_points_structure_threshold = cur.f64()?;
    c.alignment_points_dim_fraction_threshold = cur.f64()?;
    c.alignment_points_local_search_subpixel = cur.bool_()?;
    cur.pad(3)?;
    c.alignment_points_frame_percent = cur.i32()?;
    c.alignment_points_frame_number = cur.i32()?;
    c.stack_frame_percent = cur.i32()?;
    c.stack_frame_number = cur.i32()?;
    c.alignment_points_rank_pixel_stride = cur.i32()?;
    c.alignment_points_de_warp = cur.bool_()?;
    cur.pad(7)?;
    c.alignment_points_penalty_factor = cur.f64()?;
    c.stack_frames_background_fraction = cur.f64()?;
    c.stack_frames_background_blend_threshold = cur.f64()?;
    c.stack_frames_background_patch_size = cur.i32()?;
    c.stack_skip_failed_aps = cur.bool_()?;
    c.output_32bit = cur.bool_()?;
    cur.pad(2)?;
    c.output_scale = cur.f64()?;
    c.alignment_points_zero_mean = cur.bool_()?;
    c.alignment_points_refine_reference = cur.bool_()?;
    cur.pad(2)?;
    c.alignment_points_reference_frames = cur.i32()?;
    c.alignment_points_smooth_radius = cur.f64()?;
    c.alignment_points_step = cur.i32()?;
    c.stack_method = match cur.i32()? {
        1 => MppStackMethod::Warp,
        _ => MppStackMethod::Patch,
    };
    c.debayer_method = MppDebayer::from_plan_value(cur.i32()?);
    c.avi_bayer_pattern = match cur.i32()? {
        1 => MppAviBayer::Mono,
        2 => MppAviBayer::Rggb,
        3 => MppAviBayer::Bggr,
        4 => MppAviBayer::Gbrg,
        5 => MppAviBayer::Grbg,
        _ => MppAviBayer::Auto,
    };
    cur.align8()?;
    Ok(c)
}

/// mpp_ap_record_t: 10 x i32 + double structure (offset 40), 48 bytes each.
fn write_ap_record(buf: &mut Vec<u8>, r: &ApRecord) {
    put_i32(buf, r.y);
    put_i32(buf, r.x);
    put_i32(buf, r.box_y_low);
    put_i32(buf, r.box_y_high);
    put_i32(buf, r.box_x_low);
    put_i32(buf, r.box_x_high);
    put_i32(buf, r.patch_y_low);
    put_i32(buf, r.patch_y_high);
    put_i32(buf, r.patch_x_low);
    put_i32(buf, r.patch_x_high);
    put_f64(buf, r.structure);
}

fn read_ap_record(cur: &mut Cursor) -> Result<ApRecord, String> {
    let r = ApRecord {
        y: cur.i32()?,
        x: cur.i32()?,
        box_y_low: cur.i32()?,
        box_y_high: cur.i32()?,
        box_x_low: cur.i32()?,
        box_x_high: cur.i32()?,
        patch_y_low: cur.i32()?,
        patch_y_high: cur.i32()?,
        patch_x_low: cur.i32()?,
        patch_x_high: cur.i32()?,
        structure: cur.f64()?,
    };
    Ok(r)
}

pub fn serialize(run: &MppRun) -> Result<Vec<u8>, String> {
    let mut buf = Vec::with_capacity(4096);
    buf.extend_from_slice(SIDECAR_MAGIC);
    put_u32(&mut buf, SIDECAR_VERSION);
    put_u32(&mut buf, 0); // flags
    write_config(&mut buf, &run.cfg);

    // Run header.
    put_i32(&mut buf, run.num_frames as i32);
    put_i32(&mut buf, run.frame_rows as i32);
    put_i32(&mut buf, run.frame_cols as i32);
    put_i32(&mut buf, run.num_layers as i32);
    put_i32(&mut buf, run.bitdepth);
    for &v in &run.patch_yxyx {
        put_i32(&mut buf, v);
    }
    for &v in &run.intersection {
        put_i32(&mut buf, v);
    }
    put_i32(&mut buf, run.best_frame_idx);
    put_i32(&mut buf, run.stack_size as i32);
    let mh = run.intersection[1] - run.intersection[0];
    let mw = run.intersection[3] - run.intersection[2];
    put_i32(&mut buf, mh);
    put_i32(&mut buf, mw);
    put_i32(&mut buf, run.aps.records.len() as i32);
    put_i32(&mut buf, run.aps.dropped_dim as i32);
    put_i32(&mut buf, run.aps.dropped_structure as i32);
    let has_shifts = run.shifts.is_some();
    let has_bfi = run.best_frame_indices.is_some();
    buf.push(if has_shifts { 1 } else { 0 });
    buf.push(if has_bfi { 1 } else { 0 });
    put_i32(&mut buf, run.taper);
    put_i32(&mut buf, run.selected_per_ap as i32);

    // Per-frame arrays.
    for i in 0..run.num_frames {
        put_f64(&mut buf, run.quality[i]);
    }
    for i in 0..run.num_frames {
        put_f64(&mut buf, run.frame_brightness[i]);
    }
    for i in 0..run.num_frames {
        put_i32(&mut buf, if run.included[i] != 0 { 1 } else { 0 });
    }
    for i in 0..run.num_frames {
        put_f64(&mut buf, run.global_shifts[i].0);
        put_f64(&mut buf, run.global_shifts[i].1);
    }

    // Mean frame (int32 x mean_rows*cols).
    for &v in &run.mean_frame_i32 {
        put_i32(&mut buf, v);
    }

    // AP records: the engine emits them as one Vec<mpp_ap_record_t> block - the C
    // struct is self-aligned (40 bytes of i32 then the f64 at offset 40.
    // -> 48 bytes), so an align8 precedes the whole run only.
    align8(&mut buf);
    for r in &run.aps.records {
        write_ap_record(&mut buf, r);
    }
    if let Some(bfi) = run.best_frame_indices.as_ref() {
        for &v in bfi.iter() {
            put_i32(&mut buf, v);
        }
    }

    if let Some(sh) = run.shifts.as_ref() {
        put_i32(&mut buf, sh.num_frames as i32);
        put_i32(&mut buf, sh.num_aps as i32);
        for i in 0..2 * sh.num_frames * sh.num_aps {
            put_f64(&mut buf, sh.shifts[i]);
        }
        for i in 0..sh.num_frames * sh.num_aps {
            buf.push(sh.success[i]);
        }
        put_i32(&mut buf, sh.failure_counter);
    }
    let _ = (align4, put_pad);
    Ok(buf)
}

pub fn deserialize(data: &[u8]) -> Result<MppRun, String> {
    let mut cur = Cursor { d: data, pos: 0 };
    let magic = cur.take(8)?;
    if magic != SIDECAR_MAGIC {
        return Err("sidecar: bad magic".into());
    }
    let version = cur.u32()?;
    if version != SIDECAR_VERSION {
        return Err(format!("sidecar: version {version} unsupported (expected {SIDECAR_VERSION}; re-run register)"));
    }
    let _flags = cur.u32()?;
    let cfg = read_config(&mut cur)?;

    let num_frames = cur.i32()? as usize;
    let frame_rows = cur.i32()? as usize;
    let frame_cols = cur.i32()? as usize;
    let num_layers = cur.i32()? as usize;
    let bitdepth = cur.i32()?;
    let mut patch_yxyx = [0i32; 4];
    for v in &mut patch_yxyx {
        *v = cur.i32()?;
    }
    let mut intersection = [0i32; 4];
    for v in &mut intersection {
        *v = cur.i32()?;
    }
    let best_frame_idx = cur.i32()?;
    let stack_size = cur.i32()? as usize;
    let mean_rows = cur.i32()? as usize;
    let mean_cols = cur.i32()? as usize;
    let aps_count = cur.i32()? as usize;
    let dropped_dim = cur.i32()?;
    let dropped_structure = cur.i32()?;
    let has_shifts = cur.u8()? != 0;
    let has_bfi = cur.u8()? != 0;
    let taper = cur.i32()? as usize;
    let selected_per_ap = cur.i32()? as usize;

    let mut quality = Vec::with_capacity(num_frames);
    for _ in 0..num_frames {
        quality.push(cur.f64()?);
    }
    let mut frame_brightness = Vec::with_capacity(num_frames);
    for _ in 0..num_frames {
        frame_brightness.push(cur.f64()?);
    }
    let mut included = Vec::with_capacity(num_frames);
    for _ in 0..num_frames {
        included.push(if cur.i32()? != 0 { 1u8 } else { 0u8 });
    }
    let mut global_shifts = Vec::with_capacity(num_frames);
    for _ in 0..num_frames {
        let dy = cur.f64()?;
        let dx = cur.f64()?;
        global_shifts.push((dy, dx));
    }
    let mut mean_frame_i32 = Vec::with_capacity(mean_rows * mean_cols);
    for _ in 0..mean_rows * mean_cols {
        mean_frame_i32.push(cur.i32()?);
    }
    cur.align8()?;
    let mut records = Vec::with_capacity(aps_count);
    for _ in 0..aps_count {
        records.push(read_ap_record(&mut cur)?);
    }
    let bfi = if has_bfi {
        let mut v = Vec::with_capacity(aps_count * selected_per_ap);
        for _ in 0..aps_count * selected_per_ap {
            v.push(cur.i32()?);
        }
        Some(v)
    } else {
        None
    };
    let shifts = if has_shifts {
        let sn = cur.i32()? as usize;
        let sm = cur.i32()? as usize;
        let mut sh = MppShifts::new(sn, sm);
        for i in 0..2 * sn * sm {
            sh.shifts[i] = cur.f64()?;
        }
        for i in 0..sn * sm {
            sh.success[i] = cur.u8()?;
        }
        sh.failure_counter = cur.i32()?;
        Some(Box::new(sh))
    } else {
        None
    };

    Ok(MppRun {
        cfg,
        num_frames,
        frame_rows,
        frame_cols,
        num_layers,
        bitdepth,
        quality,
        frame_brightness,
        included,
        global_shifts,
        best_frame_idx,
        patch_yxyx,
        intersection,
        mean_frame_i32,
        aps: MppAps { records, dropped_dim: dropped_dim as usize, dropped_structure: dropped_structure as usize },
        stack_size,
        taper: taper as i32,
        selected_per_ap,
        best_frame_indices: bfi,
        shifts,
        cache: None,
        user_edited: 0,
    })
}

pub fn write<W: Write>(mut w: W, run: &MppRun) -> Result<(), String> {
    let buf = serialize(run)?;
    w.write_all(&buf).map_err(|e| e.to_string())
}

pub fn read<R: Read>(mut r: R) -> Result<MppRun, String> {
    let mut buf = Vec::new();
    r.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    deserialize(&buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_run() -> MppRun {
        let cfg = MppConfig::default();
        let mut aps = MppAps { records: Vec::new(), dropped_dim: 1, dropped_structure: 2 };
        for i in 0..3 {
            aps.records.push(ApRecord {
                y: 10 + i * 40,
                x: 20 + i * 40,
                box_y_low: i * 40,
                box_y_high: 40 + i * 40,
                box_x_low: 10 + i * 40,
                box_x_high: 50 + i * 40,
                patch_y_low: i * 40,
                patch_y_high: 60 + i * 40,
                patch_x_low: i * 40,
                patch_x_high: 70 + i * 40,
                structure: 0.5 + i as f64 * 0.1,
            });
        }
        let mut sh = MppShifts::new(5, 3);
        for i in 0..30 {
            sh.shifts[i] = i as f64 * 0.125 - 1.0;
            sh.success[i / 2] = (i % 3) as u8;
        }
        sh.failure_counter = 2;
        MppRun {
            cfg,
            num_frames: 5,
            frame_rows: 200,
            frame_cols: 300,
            num_layers: 3,
            bitdepth: 16,
            quality: (0..5).map(|i| i as f64 * 0.7).collect(),
            frame_brightness: (0..5).map(|i| 1000.0 + i as f64).collect(),
            included: vec![1, 0, 1, 1, 1],
            global_shifts: (0..5).map(|i| (i as f64 * -0.25, i as f64 * 0.125)).collect(),
            best_frame_idx: 3,
            patch_yxyx: [10, 190, 20, 280],
            intersection: [5, 195, 10, 290],
            mean_frame_i32: (0..190 * 280).map(|i| i % 65536).collect(),
            aps,
            stack_size: 4,
            taper: 1,
            selected_per_ap: 5,
            best_frame_indices: Some((0..15).collect()),
            shifts: Some(Box::new(sh)),
            cache: None,
            user_edited: 0,
        }
    }

    #[test]
    fn sidecar_roundtrip_v16() {
        let run = fake_run();
        let buf = serialize(&run).unwrap();
        assert_eq!(&buf[0..8], b"SIRILMPP");
        let back = deserialize(&buf).unwrap();
        assert_eq!(back.num_frames, 5);
        assert_eq!(back.bitdepth, 16);
        assert_eq!(back.intersection, [5, 195, 10, 290]);
        assert_eq!(back.stack_size, 4);
        assert_eq!(back.taper, 1);
        assert_eq!(back.selected_per_ap, 5);
        assert_eq!(back.aps.records.len(), 3);
        assert_eq!(back.aps.records[1].y, 50);
        assert_eq!(back.aps.records[2].structure, 0.7);
        assert_eq!(back.mean_frame_i32.len(), 190 * 280);
        assert_eq!(back.mean_frame_i32[12345], 12345);
        let sh = back.shifts.as_ref().unwrap();
        assert_eq!(sh.num_frames, 5);
        assert_eq!(sh.num_aps, 3);
        assert!((sh.shifts[7] - (7.0 * 0.125 - 1.0)).abs() < 1e-15);
        assert_eq!(sh.failure_counter, 2);
        assert_eq!(back.best_frame_indices.as_ref().unwrap()[14], 14);
        assert_eq!(back.cfg.frames_gauss_width, run.cfg.frames_gauss_width);
        assert!((back.cfg.alignment_points_penalty_factor - run.cfg.alignment_points_penalty_factor).abs() < 1e-15);
        assert_eq!(back.cfg.output_scale, run.cfg.output_scale);
        assert_eq!(back.cfg.stack_method, run.cfg.stack_method);
    }

    /// The config blob is the raw `mpp_config_t` snapshot: the field offsets must be the
    /// ones of the 64-bit C struct (`offsetof`), not merely a self-consistent layout.
    #[test]
    fn config_blob_matches_the_c_struct_offsets() {
        // offsets from gcc x86-64 for `struct mpp_config` (v16, 47 fields, sizeof 224)
        const C: &[(&str, usize)] = &[
            ("frames_gauss_width", 0),
            ("align_frames_sampling_stride", 4),
            ("rank_laplacian_alpha", 8),
            ("rank_float_precision", 16),
            ("frames_normalization", 17),
            ("frames_normalization_threshold", 20),
            ("bitdepth", 24),
            ("align_frames_mode", 28),
            ("align_frames_search_width", 32),
            ("align_frames_rectangle_scale_factor", 40),
            ("align_frames_border_width", 48),
            ("align_frames_rectangle_stride", 52),
            ("align_frames_rectangle_black_threshold", 56),
            ("align_frames_rectangle_min_fraction", 64),
            ("align_frames_average_frame_percent", 72),
            ("align_frames_fast_changing_object", 76),
            ("align_frames_best_frames_window_extension", 80),
            ("align_frames_seed_from_regdata", 84),
            ("alignment_points_half_box_width", 88),
            ("alignment_points_search_width", 92),
            ("alignment_points_brightness_threshold", 96),
            ("alignment_points_contrast_threshold", 100),
            ("alignment_points_structure_threshold", 104),
            ("alignment_points_dim_fraction_threshold", 112),
            ("alignment_points_local_search_subpixel", 120),
            ("alignment_points_frame_percent", 124),
            ("alignment_points_frame_number", 128),
            ("stack_frame_percent", 132),
            ("stack_frame_number", 136),
            ("alignment_points_rank_pixel_stride", 140),
            ("alignment_points_de_warp", 144),
            ("alignment_points_penalty_factor", 152),
            ("stack_frames_background_fraction", 160),
            ("stack_frames_background_blend_threshold", 168),
            ("stack_frames_background_patch_size", 176),
            ("stack_skip_failed_aps", 180),
            ("output_32bit", 181),
            ("output_scale", 184),
            ("alignment_points_zero_mean", 192),
            ("alignment_points_refine_reference", 193),
            ("alignment_points_reference_frames", 196),
            ("alignment_points_smooth_radius", 200),
            ("alignment_points_step", 208),
            ("stack_method", 212),
            ("debayer_method", 216),
            ("avi_bayer_pattern", 220),
        ];
        // Distinctive values so every field is recognisable in the blob.
        let cfg = MppConfig {
            frames_gauss_width: 0x1111_1111,
            align_frames_rectangle_scale_factor: f64::from_bits(0x4045_0000_0000_0000),
            align_frames_rectangle_min_fraction: f64::from_bits(0x4056_0000_0000_0000),
            align_frames_average_frame_percent: 0x1222_2222,
            align_frames_best_frames_window_extension: 0x1333_3333,
            alignment_points_half_box_width: 0x1444_4444,
            alignment_points_structure_threshold: f64::from_bits(0x4057_0000_0000_0000),
            alignment_points_frame_percent: 0x1555_5555,
            alignment_points_rank_pixel_stride: 0x1666_6666,
            alignment_points_penalty_factor: f64::from_bits(0x4058_0000_0000_0000),
            stack_frames_background_patch_size: 0x1777_7777,
            output_scale: f64::from_bits(0x4060_0000_0000_0000),
            alignment_points_reference_frames: 0x1888_8888,
            alignment_points_smooth_radius: f64::from_bits(0x4061_0000_0000_0000),
            alignment_points_step: 0x1999_9999,
            stack_method: MppStackMethod::Warp,
            avi_bayer_pattern: MppAviBayer::Grbg,
            ..Default::default()
        };
        let mut buf = Vec::new();
        buf.extend_from_slice(SIDECAR_MAGIC);
        put_u32(&mut buf, SIDECAR_VERSION);
        put_u32(&mut buf, 0);
        let base = buf.len();
        write_config(&mut buf, &cfg);
        assert_eq!(buf.len() - base, 224, "sizeof(mpp_config_t)");
        let at = |off: usize| base + off;
        assert_eq!(i32::from_le_bytes(buf[at(0)..at(4)].try_into().unwrap()), 0x1111_1111);
        assert_eq!(f64::from_le_bytes(buf[at(40)..at(48)].try_into().unwrap()), cfg.align_frames_rectangle_scale_factor);
        assert_eq!(f64::from_le_bytes(buf[at(64)..at(72)].try_into().unwrap()), cfg.align_frames_rectangle_min_fraction);
        assert_eq!(i32::from_le_bytes(buf[at(72)..at(76)].try_into().unwrap()), 0x1222_2222);
        assert_eq!(i32::from_le_bytes(buf[at(80)..at(84)].try_into().unwrap()), 0x1333_3333);
        assert_eq!(i32::from_le_bytes(buf[at(88)..at(92)].try_into().unwrap()), 0x1444_4444);
        assert_eq!(f64::from_le_bytes(buf[at(104)..at(112)].try_into().unwrap()), cfg.alignment_points_structure_threshold);
        assert_eq!(i32::from_le_bytes(buf[at(124)..at(128)].try_into().unwrap()), 0x1555_5555);
        assert_eq!(i32::from_le_bytes(buf[at(140)..at(144)].try_into().unwrap()), 0x1666_6666);
        assert_eq!(f64::from_le_bytes(buf[at(152)..at(160)].try_into().unwrap()), cfg.alignment_points_penalty_factor);
        assert_eq!(i32::from_le_bytes(buf[at(176)..at(180)].try_into().unwrap()), 0x1777_7777);
        assert_eq!(f64::from_le_bytes(buf[at(184)..at(192)].try_into().unwrap()), cfg.output_scale);
        assert_eq!(i32::from_le_bytes(buf[at(196)..at(200)].try_into().unwrap()), 0x1888_8888);
        assert_eq!(f64::from_le_bytes(buf[at(200)..at(208)].try_into().unwrap()), cfg.alignment_points_smooth_radius);
        assert_eq!(i32::from_le_bytes(buf[at(208)..at(212)].try_into().unwrap()), 0x1999_9999);
        assert_eq!(i32::from_le_bytes(buf[at(212)..at(216)].try_into().unwrap()), 1, "stack_method Warp");
        assert_eq!(i32::from_le_bytes(buf[at(220)..at(224)].try_into().unwrap()), 5, "avi_bayer Grbg");
        let _ = C;
    }

    #[test]
    fn sidecar_rejects_bad_magic_and_old_version() {
        let mut buf = serialize(&fake_run()).unwrap();
        buf[0] = b'X';
        assert!(deserialize(&buf).is_err());
        let mut buf = serialize(&fake_run()).unwrap();
        buf[8] = 15; // version 15
        assert!(deserialize(&buf).is_err());
    }
}
