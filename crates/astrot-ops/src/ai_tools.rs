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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MtfParams {
    /// Shadow clipping point of each of the three channels.
    pub s: [f32; 3],
    /// Midtone parameter of each of the three channels.
    pub m: [f32; 3],
    /// Highlight clipping point of each of the three channels.
    pub h: [f32; 3],
}

impl Default for MtfParams {
    fn default() -> Self {
        Self { s: [0.0; 3], m: [0.5; 3], h: [1.0; 3] }
    }
}

/// TStar `StarNetRunner.cpp`: the Midtone Transfer Function, `x` mapped through the midtone
/// parameter `m`. Returns 0 for `x <= 0`, 1 for `x >= 1` and 0.5 for a degenerate denominator.
pub fn mtf_calc(x: f32, m: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let num = (m - 1.0) * x;
    let den = (2.0 * m - 1.0) * x - m;
    if den.abs() < 1e-9 {
        return 0.5;
    }
    (num / den).clamp(0.0, 1.0)
}

/// TStar `StarNetRunner.cpp`: the inverse of [`mtf_calc`], recovering the value a stretched
/// sample came from. Returns 0 for a degenerate denominator.
pub fn mtf_calc_inv(y: f32, m: f32) -> f32 {
    if y <= 0.0 {
        return 0.0;
    }
    if y >= 1.0 {
        return 1.0;
    }
    let num = m * y;
    let den = (2.0 * m - 1.0) * y - m + 1.0;
    if den.abs() < 1e-9 {
        return 0.0;
    }
    (num / den).clamp(0.0, 1.0)
}

/// TStar `StarNetRunner.cpp`: the median and the Median Absolute Deviation of one channel of
/// an interleaved buffer. The sample count is kept below 200 000 by subsampling, as in TStar,
/// and the median is the upper one of an even sample count (`nth_element` at `n / 2`).
pub fn median_mad(data: &[f32], step: usize, offset: usize) -> (f32, f32) {
    if data.is_empty() || step == 0 {
        return (0.0, 0.0);
    }
    let total = data.len() / step;
    let stride = if total > 200_000 { (total / 100_000).max(1) } else { 1 };
    let mut samples: Vec<f32> = (0..total).step_by(stride).map(|i| data[i * step + offset]).collect();
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let n = samples.len();
    let median = *samples.select_nth_unstable_by(n / 2, f32::total_cmp).1;
    let mut absdevs: Vec<f32> = crate::parx::map_collect(&samples[..], |v| (v - median).abs());
    let mad = *absdevs.select_nth_unstable_by(n / 2, f32::total_cmp).1;
    // 1.4826 makes the MAD a consistent estimator of sigma for a normal distribution.
    (median, mad * 1.4826)
}

/// TStar `StarNetWorker::computeMtfParams`: the PixInsight auto-stretch parameters, with the
/// shadows clipping at `median - 2.8 * MAD` and the target background at 0.25. Channels the
/// image does not have repeat the parameters of the first one.
pub fn compute_mtf_params(data: &[f32], channels: usize) -> MtfParams {
    const SHADOWS_CLIPPING: f32 = -2.8;
    const TARGET_BG: f32 = 0.25;
    let mut p = MtfParams::default();
    for c in 0..3 {
        let ch_idx = if channels == 1 { 0 } else { c };
        if ch_idx >= channels {
            p.s[c] = p.s[0];
            p.m[c] = p.m[0];
            p.h[c] = p.h[0];
            continue;
        }
        let (med, mad0) = median_mad(data, channels, ch_idx);
        let mad = if mad0 == 0.0 { 0.001 } else { mad0 };
        let (s_val, m_val, h_val) = if med <= 0.5 {
            let c0 = (med + SHADOWS_CLIPPING * mad).max(0.0);
            (c0, mtf_calc(med - c0, TARGET_BG), 1.0)
        } else {
            // Inverted (negative) image: the clipping is mirrored.
            let c1 = (med - SHADOWS_CLIPPING * mad).min(1.0);
            (0.0, 1.0 - mtf_calc(c1 - med, TARGET_BG), c1)
        };
        p.s[c] = s_val;
        p.m[c] = m_val;
        p.h[c] = h_val;
    }
    p
}

/// TStar `StarNetWorker::applyMtf`: the forward auto-stretch of every sample, in place.
pub fn apply_mtf(data: &mut [f32], channels: usize, p: &MtfParams) {
    if channels == 0 {
        return;
    }
    for i in 0..data.len() / channels {
        for c in 0..channels {
            let idx = i * channels + c;
            let k = if c >= 3 { 0 } else { c };
            let range = if p.h[k] - p.s[k] < 1e-9 { 1e-9 } else { p.h[k] - p.s[k] };
            let vn = ((data[idx] - p.s[k]) / range).clamp(0.0, 1.0);
            data[idx] = mtf_calc(vn, p.m[k]);
        }
    }
}

/// TStar `StarNetWorker::invertMtf`: the inverse of [`apply_mtf`], in place.
pub fn invert_mtf(data: &mut [f32], channels: usize, p: &MtfParams) {
    if channels == 0 {
        return;
    }
    for i in 0..data.len() / channels {
        for c in 0..channels {
            let idx = i * channels + c;
            let k = if c >= 3 { 0 } else { c };
            let vn = mtf_calc_inv(data[idx], p.m[k]);
            let range = p.h[k] - p.s[k];
            data[idx] = (vn * range + p.s[k]).clamp(0.0, 1.0);
        }
    }
}

/// TStar `StarNetWorker::process`: the size StarNet++ is given, at least 512 pixels wide and
/// tall and a multiple of 32 in both directions.
pub fn starnet_pad(width: usize, height: usize) -> (usize, usize) {
    let mut w = width.max(512);
    let mut h = height.max(512);
    if !w.is_multiple_of(32) {
        w += 32 - (w % 32);
    }
    if !h.is_multiple_of(32) {
        h += 32 - (h % 32);
    }
    (w, h)
}

/// TStar `StarNetWorker::process`: pad a `width` x `height` image to `pad_w` x `pad_h` by
/// replicating the last column and the last row.
pub fn pad_replicate(data: &[f32], width: usize, height: usize, channels: usize, pad_w: usize, pad_h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; pad_w * pad_h * channels];
    if pad_w == 0 || pad_h == 0 || channels == 0 || width == 0 || height == 0 {
        return out;
    }
    crate::parx::chunks_exact_mut_enum(&mut out, pad_w * channels, |y, row| {
        let sy = y.min(height - 1);
        for x in 0..pad_w {
            let sx = x.min(width - 1);
            let src = (sy * width + sx) * channels;
            let dst = x * channels;
            row[dst..dst + channels].copy_from_slice(&data[src..src + channels]);
        }
    });
    out
}

/// TStar `ImageBuffer::crop`: the top-left `width` x `height` corner of a `pad_w` wide buffer.
pub fn crop(data: &[f32], pad_w: usize, width: usize, height: usize, channels: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; width * height * channels];
    if width == 0 || height == 0 || channels == 0 {
        return out;
    }
    crate::parx::chunks_exact_mut_enum(&mut out, width * channels, |y, row| {
        let src = y * pad_w * channels;
        row.copy_from_slice(&data[src..src + width * channels]);
    });
    out
}

/// Siril `starnet -upscale`: an interleaved image resized to `nw` x `nh` by `cvResizeGaussian`
/// with `OPENCV_AREA` on float data and without the de-ringing clamp, as Siril enlarges the
/// stretched image 2x before StarNet and brings the starless result back to its size.
pub fn resize_area(data: &[f32], w: usize, h: usize, channels: usize, nw: usize, nh: usize) -> Vec<f32> {
    if channels == 0 || w == 0 || h == 0 || nw == 0 || nh == 0 {
        return vec![0.0; nw * nh * channels];
    }
    let planes: Vec<Vec<f32>> = (0..channels).map(|c| crate::parx::collect_range(w * h, |i| data[i * channels + c])).collect();
    let refs: Vec<&[f32]> = planes.iter().map(Vec::as_slice).collect();
    let res = crate::cvresize::cv_resize(&refs, w, h, nw, nh, crate::cvresize::CvInterp::Area, crate::cvresize::CvDepth::F32, false);
    crate::parx::collect_range(nw * nh * channels, |i| res[i % channels][i / channels])
}

/// TStar `StarNetWorker::process`: a single channel repeated three times, because StarNet++
/// only accepts three-channel TIFF files.
pub fn mono_to_rgb(data: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0f32; data.len() * 3];
    crate::parx::chunks_exact_mut_enum(&mut out, 3, |i, px| {
        let v = data[i];
        px[0] = v;
        px[1] = v;
        px[2] = v;
    });
    out
}

/// TStar `StarNetWorker::process`: a three-channel result averaged back into one channel, the
/// way a mono image is recovered after StarNet++ has seen it as RGB.
pub fn rgb_to_mono(data: &[f32]) -> Vec<f32> {
    crate::parx::collect_range(data.len() / 3, |i| (data[i * 3] + data[i * 3 + 1] + data[i * 3 + 2]) / 3.0)
}

/// TStar `StarNetWorker::process`: bring a result that came back in the 16-bit range
/// (`dMax > 1`) back into `[0, 1]`, in place.
pub fn normalize_from_16bit(data: &mut [f32]) {
    let dmax = data.iter().fold(-1e9f32, |a, v| a.max(*v));
    if dmax > 1.0 {
        crate::parx::each_mut(&mut (data)[..], |v| {
            *v *= 1.0 / 65535.0;
        });
    }
}

/// TStar `src/io/SimpleTiffWriter.cpp`: the 16-bit sample a normalised value becomes, the
/// value multiplied by 65535, clamped and truncated.
pub fn word16(v: f32) -> u16 {
    (v * 65535.0).clamp(0.0, 65535.0) as u16
}

/// TStar `StarNetWorker::process`: the arguments StarNet++ is started with: `-i`, `-o` and `-s`
/// on macOS, the input, the output and the tile stride as positionals elsewhere.
pub fn starnet_args(input: &str, output: &str, stride: i64) -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec!["-i".into(), input.into(), "-o".into(), output.into(), "-s".into(), stride.to_string()]
    } else {
        vec![input.to_string(), output.to_string(), stride.to_string()]
    }
}

/// TStar `StarNetDialog::onRun`: the star mask of a StarNet run, `(original - starless) /
/// (1 - starless)` clamped to `[0, 1]`, or the plain difference where the starless sample is 1.
pub fn star_mask(original: &[f32], starless: &[f32]) -> Vec<f32> {
    crate::parx::collect_range(original.len().min(starless.len()), |i| {
        let (sll, orig) = (starless[i], original[i]);
        let denom = 1.0 - sll;
        let subtracted = orig - sll;
        if denom > 1e-6 { (subtracted / denom).clamp(0.0, 1.0) } else { subtracted.clamp(0.0, 1.0) }
    })
}

/// The current StarNet2 build uses named options; the legacy `rgb_starnet++` CLI
/// uses positional arguments. Recognize the vendor's `starnet2[.exe]` name without
/// changing legacy scripts. Renamed binaries should retain a `starnet2` prefix.
pub fn starnet_args_for_executable(program: &str, input: &str, output: &str, stride: i64) -> Vec<String> {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
    if name.starts_with("starnet2") {
        vec!["--input".into(), input.into(), "--output".into(), output.into(), "--stride".into(), stride.to_string()]
    } else {
        starnet_args(input, output, stride)
    }
}

/// TStar `GraXpertWorker::process`: the arguments of the GraXpert command line interface.
pub fn graxpert_args(input: &str, is_denoise: bool, smoothing: f64, strength: f64, ai_version: &str, use_gpu: bool) -> Vec<String> {
    let op = if is_denoise { "denoising" } else { "background-extraction" };
    let mut a = vec![
        "-cmd".to_string(),
        op.to_string(),
        input.to_string(),
        "-cli".to_string(),
        "-gpu".to_string(),
        if use_gpu { "true" } else { "false" }.to_string(),
    ];
    if is_denoise {
        a.push("-strength".to_string());
        a.push(format!("{strength:.2}"));
        a.push("-batch_size".to_string());
        a.push(if use_gpu { "4" } else { "1" }.to_string());
        if !ai_version.is_empty() && ai_version != "Latest (auto)" {
            a.push("-ai_version".to_string());
            a.push(ai_version.to_string());
        }
    } else {
        a.push("-smoothing".to_string());
        a.push(format!("{smoothing:.2}"));
    }
    a
}

/// TStar `RARRunner::run`: the arguments of the python worker of the Residual Aberration
/// Removal, whose model is a file the user points at. `models_dir` is the root of the model
/// store the model comes from: the Intel macOS bridge loads only those models (ONNX Runtime
/// 1.23.2 there), so the worker is told it.
#[allow(clippy::too_many_arguments)]
pub fn rar_args(
    script: &str,
    input: &str,
    output: &str,
    model: &str,
    patch: i64,
    overlap: i64,
    provider: &str,
    models_dir: Option<&std::path::Path>,
) -> Vec<String> {
    let mut args = vec![
        script.to_string(),
        "--input".to_string(),
        input.to_string(),
        "--output".to_string(),
        output.to_string(),
        "--model".to_string(),
        model.to_string(),
        "--patch".to_string(),
        patch.to_string(),
        "--overlap".to_string(),
        overlap.to_string(),
        "--provider".to_string(),
        provider.to_string(),
    ];
    if let Some(dir) = models_dir {
        args.push(format!("--models-dir={}", dir.display()));
    }
    args
}

/// TStar `GraXpertWorker::process`: the file GraXpert writes next to the staged input, whose
/// base name is `<stem>` and whose extension it keeps.
pub fn graxpert_output(input: &str) -> String {
    let p = std::path::Path::new(input);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "tiff".to_string());
    match p.parent() {
        Some(dir) => dir.join(format!("{stem}_GraXpert.{ext}")).to_string_lossy().into_owned(),
        None => format!("{stem}_GraXpert.{ext}"),
    }
}

/// TStar `CosmicClarityWorker::process`: the super-resolution factor the combo box stands for.
pub fn cosmic_scale(scale_factor: &str) -> i64 {
    if scale_factor.contains('3') {
        3
    } else if scale_factor.contains('4') {
        4
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starnet_legacy_and_current_cli_keep_distinct_arguments() {
        let legacy: &[&str] =
            if cfg!(target_os = "macos") { &["-i", "in.tif", "-o", "out.tif", "-s", "256"] } else { &["in.tif", "out.tif", "256"] };
        assert_eq!(starnet_args_for_executable("/opt/rgb_starnet++", "in.tif", "out.tif", 256), legacy);
        assert_eq!(
            starnet_args_for_executable(r"C:\Program Files\StarNet2\bin\starnet2.exe", "in file.tif", "out.tif", 256),
            ["--input", "in file.tif", "--output", "out.tif", "--stride", "256"]
        );
    }

    #[test]
    fn mtf_round_trips() {
        for m in [0.1f32, 0.25, 0.5, 0.75, 0.9] {
            for x in [0.01f32, 0.1, 0.3, 0.5, 0.7, 0.99] {
                let y = mtf_calc(x, m);
                assert!((0.0..=1.0).contains(&y));
                assert!((mtf_calc_inv(y, m) - x).abs() < 1e-5, "m={m} x={x} y={y}");
            }
        }
        assert_eq!(mtf_calc(-1.0, 0.25), 0.0);
        assert_eq!(mtf_calc(2.0, 0.25), 1.0);
    }

    #[test]
    fn pad_is_a_multiple_of_32() {
        assert_eq!(starnet_pad(640, 480), (640, 512));
        assert_eq!(starnet_pad(100, 100), (512, 512));
        assert_eq!(starnet_pad(513, 513), (544, 544));
    }

    #[test]
    fn area_resize_keeps_channels_apart_and_halves_by_block_means() {
        // Two channels, 4 x 2: the halving of an area resize is the mean of each 2 x 2 block.
        let data: Vec<f32> = (0..8).flat_map(|i| [i as f32 / 8.0, 0.5]).collect();
        let half = resize_area(&data, 4, 2, 2, 2, 1);
        assert_eq!(half.len(), 4);
        // The blocks hold the pixels 0, 1, 4, 5 and 2, 3, 6, 7 (values i / 8).
        for (k, expected) in [(0usize, 10.0 / 32.0), (2, 18.0 / 32.0)] {
            assert!((half[k] - expected).abs() < 1e-6, "{k}: {} vs {expected}", half[k]);
        }
        assert!(half.iter().skip(1).step_by(2).all(|v| (v - 0.5).abs() < 1e-6), "the flat channel stays flat");
        let double = resize_area(&data, 4, 2, 2, 8, 4);
        assert_eq!(double.len(), 8 * 4 * 2);
        assert!(double.iter().skip(1).step_by(2).all(|v| (v - 0.5).abs() < 1e-6));
    }

    #[test]
    fn star_mask_is_the_share_of_the_removed_stars() {
        let m = star_mask(&[0.6, 0.2, 1.0, 0.1], &[0.2, 0.2, 1.0, 0.3]);
        assert!((m[0] - 0.5).abs() < 1e-6);
        assert_eq!(&m[1..], &[0.0, 0.0, 0.0]);
    }

    #[test]
    fn median_mad_of_a_known_set() {
        let data = [1.0f32, 2.0, 3.0, 4.0, 100.0];
        let (med, mad) = median_mad(&data, 1, 0);
        assert_eq!(med, 3.0);
        assert!((mad - 1.0 * 1.4826).abs() < 1e-6);
    }
}
