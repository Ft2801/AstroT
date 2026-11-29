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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MppAlignMode {
    Surface = 0,
    Planet = 1,
}

/// Stage C stacking engine (`enum mpp_stack_method`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MppStackMethod {
    Patch = 0,
    Warp = 1,
}

/// AVI Bayer-pattern hint (`enum mpp_avi_bayer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MppAviBayer {
    Auto = 0,
    Mono = 1,
    Rggb = 2,
    Bggr = 3,
    Gbrg = 4,
    Grbg = 5,
}

/// Demosaic algorithm selector for Stage C CFA reads. Mirrors the engine's
/// `interpolation_method` values from core/settings.h (VNG=0, ...).
/// Only the variants the engine's mpp offers are exposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MppDebayer {
    // Discriminants = the engine interpolation_method (settings.h):
    // BILINEAR=0, VNG=1, AHD=2, AMAZE=3, DCB=4, HPHD=5, IGV=6, LMMSE=7, RCD=8.
    Bilinear = 0,
    Vng = 1,
    Ahd = 2,
    Amaze = 3,
    Dcb = 4,
    Hphd = 5,
    Igv = 6,
    Lmmse = 7,
    Rcd = 8,
    /// rc / astrophoto supersampling path - serialised as BILINEAR (the MPP debayer combo has
    /// no equivalent).
    SuperPixel = -1,
}

impl MppDebayer {
    /// the engine interpolation_method value this variant serialises to.
    pub fn plan_value(self) -> i32 {
        match self {
            MppDebayer::Bilinear | MppDebayer::SuperPixel => 0,
            MppDebayer::Vng => 1,
            MppDebayer::Ahd => 2,
            MppDebayer::Amaze => 3,
            MppDebayer::Dcb => 4,
            MppDebayer::Hphd => 5,
            MppDebayer::Igv => 6,
            MppDebayer::Lmmse => 7,
            MppDebayer::Rcd => 8,
        }
    }
    pub fn from_plan_value(v: i32) -> Self {
        match v {
            1 => MppDebayer::Vng,
            2 => MppDebayer::Ahd,
            3 => MppDebayer::Amaze,
            4 => MppDebayer::Dcb,
            5 => MppDebayer::Hphd,
            6 => MppDebayer::Igv,
            7 => MppDebayer::Lmmse,
            8 => MppDebayer::Rcd,
            _ => MppDebayer::Bilinear,
        }
    }
}

/// `struct mpp_config` - see mpp_config.h for the field documentation;
/// names match the C struct one-to-one.
#[derive(Debug, Clone, PartialEq)]
pub struct MppConfig {
    pub frames_gauss_width: i32,
    pub align_frames_sampling_stride: i32,
    pub rank_laplacian_alpha: f64,
    pub rank_float_precision: bool,

    pub frames_normalization: bool,
    pub frames_normalization_threshold: i32,
    pub bitdepth: i32,

    pub align_frames_mode: MppAlignMode,
    pub align_frames_search_width: i32,
    pub align_frames_rectangle_scale_factor: f64,
    pub align_frames_border_width: i32,
    pub align_frames_rectangle_stride: i32,
    pub align_frames_rectangle_black_threshold: i32,
    pub align_frames_rectangle_min_fraction: f64,
    pub align_frames_average_frame_percent: i32,
    pub align_frames_fast_changing_object: bool,
    pub align_frames_best_frames_window_extension: i32,
    pub align_frames_seed_from_regdata: bool,

    pub alignment_points_half_box_width: i32,
    pub alignment_points_search_width: i32,
    pub alignment_points_brightness_threshold: i32,
    pub alignment_points_contrast_threshold: i32,
    pub alignment_points_structure_threshold: f64,
    pub alignment_points_dim_fraction_threshold: f64,
    pub alignment_points_local_search_subpixel: bool,

    pub alignment_points_frame_percent: i32,
    pub alignment_points_frame_number: i32,
    pub stack_frame_percent: i32,
    pub stack_frame_number: i32,
    pub alignment_points_rank_pixel_stride: i32,
    pub alignment_points_de_warp: bool,
    pub alignment_points_penalty_factor: f64,

    pub stack_frames_background_fraction: f64,
    pub stack_frames_background_blend_threshold: f64,
    pub stack_frames_background_patch_size: i32,
    pub stack_skip_failed_aps: bool,

    pub output_32bit: bool,
    pub output_scale: f64,

    pub alignment_points_zero_mean: bool,
    pub alignment_points_refine_reference: bool,
    /// A failed local search is measured again with a wider phase-1 window (the reference does;
    /// `-no-retry` keeps the first answer and lets the neighbours fill it in).
    pub alignment_points_retry: bool,
    /// A failed point takes the median shift of the points around it that succeeded on the same
    /// frame (at least three within two grid steps) instead of being left out of that frame; the
    /// shifts that were measured stay as they are (`-fill-failed`).
    pub alignment_points_fill_failed: bool,
    /// How a point is registered on a frame: 0 the reference's exhaustive normalised
    /// correlation, 1 the gradients of the point (Lucas-Kanade, coarse to fine), much cheaper.
    pub alignment_points_method: u8,
    /// The kernel the warp engine reads the frames with: 0 Lanczos4 (64 samples, the reference),
    /// 1 bicubic (16), 2 bilinear (4), 3 separable Catmull-Rom (16, no fixed point table);
    /// `-warp-interp=`.
    pub stack_warp_interp: u8,
    pub alignment_points_reference_frames: i32,
    pub alignment_points_smooth_radius: f64,
    pub alignment_points_step: i32,

    pub stack_method: MppStackMethod,

    pub debayer_method: MppDebayer,

    pub avi_bayer_pattern: MppAviBayer,
}

impl Default for MppConfig {
    /// `mpp_config_defaults()`.
    fn default() -> Self {
        Self {
            frames_gauss_width: 7,
            align_frames_sampling_stride: 2,
            rank_laplacian_alpha: 1.0 / 256.0,
            rank_float_precision: true,
            frames_normalization: true,
            frames_normalization_threshold: 15,
            bitdepth: 16,

            align_frames_mode: MppAlignMode::Planet,
            align_frames_search_width: 34,
            align_frames_rectangle_scale_factor: 3.0,
            align_frames_border_width: 10,
            align_frames_rectangle_stride: 2,
            align_frames_rectangle_black_threshold: 10240,
            align_frames_rectangle_min_fraction: 0.7,
            align_frames_average_frame_percent: 5,
            align_frames_fast_changing_object: false,
            align_frames_best_frames_window_extension: 2,
            align_frames_seed_from_regdata: true,

            alignment_points_half_box_width: 24,
            alignment_points_search_width: 14,
            alignment_points_brightness_threshold: 10,
            alignment_points_contrast_threshold: 0,
            alignment_points_structure_threshold: 0.04,
            alignment_points_dim_fraction_threshold: 0.6,
            alignment_points_local_search_subpixel: false,

            alignment_points_frame_percent: 100,
            alignment_points_frame_number: -1,
            stack_frame_percent: 100,
            stack_frame_number: -1,
            alignment_points_rank_pixel_stride: 2,
            alignment_points_de_warp: true,
            alignment_points_penalty_factor: 0.00025,

            stack_frames_background_fraction: 0.3,
            stack_frames_background_blend_threshold: 0.2,
            stack_frames_background_patch_size: 100,
            stack_skip_failed_aps: false,

            output_32bit: false,
            output_scale: 1.0,

            alignment_points_zero_mean: false,
            alignment_points_refine_reference: true,
            alignment_points_retry: true,
            alignment_points_fill_failed: false,
            alignment_points_method: 0,
            stack_warp_interp: 0,
            alignment_points_reference_frames: 0,
            alignment_points_smooth_radius: 2.5,
            alignment_points_step: 0,

            stack_method: MppStackMethod::Patch,

            debayer_method: MppDebayer::Lmmse,

            avi_bayer_pattern: MppAviBayer::Auto,
        }
    }
}

impl MppConfig {
    /// `mpp_cfg_half_patch_width()`.
    pub fn half_patch_width(&self) -> i32 {
        if self.alignment_points_step > 0 {
            let overlap = (self.alignment_points_half_box_width * 3) / 4;
            return (self.alignment_points_step + overlap + 1) / 2;
        }
        (self.alignment_points_half_box_width * 3) / 2
    }

    /// `mpp_cfg_step_size()`.
    pub fn step_size(&self) -> i32 {
        if self.alignment_points_step > 0 {
            return self.alignment_points_step;
        }
        (self.half_patch_width() * 3) / 2
    }

    /// `mpp_cfg_threshold_scale()`.
    pub fn threshold_scale(&self) -> f64 {
        if self.bitdepth == 8 { 1.0 } else { 256.0 }
    }

    /// `mpp_bitdepth_from_fits_bitpix()`: only BYTE_IMG (8) maps to 8.
    pub fn bitdepth_from_fits_bitpix(fits_bitpix: i32) -> i32 {
        if fits_bitpix == 8 { 8 } else { 16 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_plan() {
        let c = MppConfig::default();
        assert_eq!(c.frames_gauss_width, 7);
        assert_eq!(c.alignment_points_half_box_width, 24);
        assert_eq!(c.half_patch_width(), 36);
        assert_eq!(c.step_size(), 54);
        assert_eq!(c.threshold_scale(), 256.0);
        let c8 = MppConfig { bitdepth: 8, ..Default::default() };
        assert_eq!(c8.threshold_scale(), 1.0);
    }

    #[test]
    fn decoupled_step_geometry() {
        let c = MppConfig { alignment_points_step: 20, ..Default::default() };
        // overlap = 24*3/4 = 18; half_patch = ceil((20+18)/2) = 19
        assert_eq!(c.half_patch_width(), 19);
        assert_eq!(c.step_size(), 20);
    }
}
