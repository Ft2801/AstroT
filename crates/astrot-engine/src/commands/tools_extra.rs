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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

// ------------------------------------------------------------------ save_webp

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WebpParams {
    file: String,
    quality: f32,
    lossless: bool,
}

fn parse_save_webp(args: &[String]) -> Result<Value> {
    let mut file: Option<String> = None;
    let mut quality = 90.0f32;
    let mut lossless = false;
    for a in args {
        let l = a.to_ascii_lowercase();
        if let Some(v) = l.strip_prefix("-quality=") {
            quality = v.parse().map_err(|_| Error::param("save_webp", format!("Invalid argument to {a}, aborting.")))?;
            if !(0.0..=100.0).contains(&quality) {
                return Err(Error::param("save_webp", format!("Invalid argument to {a}, aborting.")));
            }
        } else if l == "-lossless" {
            lossless = true;
        } else if a.starts_with('-') {
            return Err(Error::param("save_webp", format!("Unknown parameter {a}, aborting.")));
        } else if file.is_none() {
            file = Some(a.clone());
        } else {
            return Err(Error::param("save_webp", format!("Unknown parameter {a}, aborting.")));
        }
    }
    let Some(file) = file else {
        return Err(words::usage_err("save_webp <file.webp> [-quality=0..100] [-lossless]"));
    };
    ser(&WebpParams { file, quality, lossless })
}

fn exec_save_webp(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: WebpParams = de(v)?;
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    let path = e.resolve(&p.file);
    if let Some(parent) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
    }
    let bytes = astrot_io::export::webp_bytes(img, p.quality, p.lossless, !img.meta.display_top_down)?;
    astrot_io::export::write_bytes(&path, &bytes)?;
    let size = bytes.len();
    drop(bytes);
    Ok(Outcome {
        messages: vec![format!("Saving image: {}", path.display())],
        data: Some(json!({ "file": path.to_string_lossy(), "bytes": size, "quality": p.quality, "lossless": p.lossless })),
    })
}

// ------------------------------------------------------------------ dither_analysis

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DitherParams {
    file: String,
    /// `-out=`: where to write the text report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    out: Option<String>,
}

fn parse_dither_analysis(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else {
        return Err(words::usage_err("dither_analysis <file.sasd> [-out=report.txt]"));
    };
    for a in args {
        if a.starts_with('-') && !a.starts_with("-out=") {
            return Err(Error::param("dither_analysis", format!("Unknown parameter {a}, aborting.")));
        }
        if *a == "-out=" {
            return Err(Error::param("dither_analysis", "Missing argument to -out=, aborting."));
        }
    }
    ser(&DitherParams { file: (*file).to_string(), out: words::opt(args, "out").map(str::to_string) })
}

fn dither_report(p: &DitherParams, stats: &astrot_ops::dither::DitherStats) -> String {
    let mut lines = vec![
        format!("Dither analysis of {}", p.file),
        format!("  frames                 : {}", stats.n),
        format!("  RMS offset (px)        : {:.3}", stats.rms_offset),
        format!("  mean / max radius (px) : {:.3} / {:.3}", stats.mean_radius, stats.max_radius),
        format!("  mean / max step (px)   : {:.3} / {:.3}", stats.mean_step, stats.max_step),
        format!("  spread x / y (px)      : {:.3} / {:.3}", stats.span_x, stats.span_y),
        format!("  standard deviation     : {:.3} / {:.3}", stats.std_dx, stats.std_dy),
        format!("  coverage (px^2)        : {:.1}", stats.coverage_px),
        format!("  preferred direction    : {:.1} deg", stats.pref_dir),
        format!("  flip transitions       : {}", stats.n_flip_transitions),
        format!(
            "  linearity / drift / direction : {:.2} / {:.2} / {:.2}",
            stats.linearity_ratio, stats.temporal_drift_corr, stats.dir_consistency
        ),
        format!("  walking noise          : {}", if stats.is_walking { "detected" } else { "not detected" }),
        format!(
            "  clusters               : {} (mean {:.2} frames, largest {}, threshold {:.2} px)",
            stats.n_clusters, stats.mean_cluster_size, stats.max_cluster_size, stats.step_threshold
        ),
        format!("  clustered frames share : {:.1}%", stats.clustered_frac * 100.0),
        format!("  clustering             : {}", if stats.is_clustered { "detected" } else { "not detected" }),
    ];
    if stats.is_walking {
        lines.push("  The dither offsets form a near-linear track: fixed pattern noise will walk.".to_string());
    }
    lines.push(String::new());
    lines.join("\n")
}

fn exec_dither_analysis(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: DitherParams = de(v)?;
    let path = e.resolve(&p.file);
    let text = std::fs::read_to_string(&path).map_err(|err| Error::io(&path, err))?;
    let sasd = astrot_ops::dither::parse_dither_set(&text);
    if sasd.transforms.is_empty() {
        return Err(Error::param("dither_analysis", format!("No frame transform found in {}", path.display())));
    }
    let stats = astrot_ops::dither::analyze(&sasd);
    let report = dither_report(&p, &stats);
    if let Some(out) = &p.out {
        let out_path = e.resolve(out);
        if let Some(parent) = out_path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
        }
        astrot_io::export::write_bytes(&out_path, report.as_bytes())?;
    }
    let mut messages: Vec<String> = report.lines().map(str::to_string).collect();
    messages.push(format!(
        "{} frames, RMS offset {:.3} px, mean step {:.3} px, {}",
        stats.n,
        stats.rms_offset,
        stats.mean_step,
        if stats.is_walking { "walking noise detected" } else { "no walking noise" }
    ));
    Ok(Outcome {
        messages,
        data: Some(json!({
            "frames": stats.n,
            "rms_offset": stats.rms_offset,
            "mean_radius": stats.mean_radius,
            "max_radius": stats.max_radius,
            "mean_step": stats.mean_step,
            "max_step": stats.max_step,
            "std_dx": stats.std_dx,
            "std_dy": stats.std_dy,
            "coverage_px": stats.coverage_px,
            "pref_dir": stats.pref_dir,
            "span_x": stats.span_x,
            "span_y": stats.span_y,
            "n_flip_transitions": stats.n_flip_transitions,
            "linearity_ratio": stats.linearity_ratio,
            "temporal_drift_corr": stats.temporal_drift_corr,
            "dir_consistency": stats.dir_consistency,
            "is_walking": stats.is_walking,
            "n_clusters": stats.n_clusters,
            "mean_cluster_size": stats.mean_cluster_size,
            "max_cluster_size": stats.max_cluster_size,
            "clustered_frac": stats.clustered_frac,
            "step_threshold": stats.step_threshold,
            "is_clustered": stats.is_clustered,
        })),
    })
}

// ------------------------------------------------------------------ save_psb

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PsbParams {
    file: String,
}

fn parse_save_psb(args: &[String]) -> Result<Value> {
    let pos = words::positionals(args);
    let [file] = pos.as_slice() else {
        return Err(words::usage_err("save_psb <file.psb>"));
    };
    if args.iter().any(|a| a.starts_with('-')) {
        let unknown = args.iter().find(|a| a.starts_with('-')).map(String::as_str).unwrap_or("");
        return Err(Error::param("save_psb", format!("Unknown parameter {unknown}, aborting.")));
    }
    ser(&PsbParams { file: (*file).to_string() })
}

fn exec_save_psb(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PsbParams = de(v)?;
    let img = e.image.as_ref().ok_or(Error::NoImage)?;
    let path = e.resolve(&p.file);
    if let Some(parent) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
    }
    let bytes = astrot_io::export::psb_bytes(img, !img.meta.display_top_down)?;
    let size = bytes.len();
    astrot_io::export::write_bytes(&path, &bytes)?;
    drop(bytes);
    Ok(Outcome {
        messages: vec![format!(
            "Saving image: {} (Photoshop large document, {} x {}, {} bytes)",
            path.display(),
            img.width(),
            img.height(),
            size
        )],
        data: Some(json!({ "file": path.to_string_lossy(), "bytes": size })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "dither_analysis",
            aliases: &["dithering_analysis"],
            usage: "dither_analysis <file.sasd> [-out=report.txt]",
            summary: "Dither analysis of a registered sequence: where the centre of every frame went, the size of the steps, meridian flips, walking noise and clusters",
            origins: &[Origin::Toolkit],
            needs_image: false,
            records_history: false,
            parse: parse_dither_analysis,
            exec: exec_dither_analysis,
            params: &[],
        },
        CommandSpec {
            name: "save_psb",
            aliases: &["savepsb"],
            usage: "save_psb <file.psb>",
            summary: "Save the image as a Photoshop large document: 8 bits, RGB or grey, one plane per channel",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: false,
            parse: parse_save_psb,
            exec: exec_save_psb,
            params: &[],
        },
        CommandSpec {
            name: "save_webp",
            aliases: &["savewebp"],
            usage: "save_webp <file.webp> [-quality=0..100] [-lossless]",
            summary: "Save the image as a WebP picture, 8 bits, lossy at the given quality or lossless",
            origins: &[Origin::Toolkit],
            needs_image: true,
            records_history: false,
            parse: parse_save_webp,
            exec: exec_save_webp,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn engine_with(dir: &std::path::Path, data: Vec<f32>, w: usize, h: usize, c: usize) -> Engine {
        let mut e = Engine::new();
        e.cwd = dir.to_path_buf();
        e.image = Some(Image::from_planar(w, h, c, data).unwrap());
        e
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-tools-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_dither_analysis_reads_a_sasd_file_and_writes_its_report() {
        let dir = scratch("dither");
        // Six frames on a small grid, one of them rotated by 180 degrees.
        let sasd = "REF_SHAPE: 100, 200\n\
                    FILE: f1.fit\nKIND: affine\nMATRIX: 1, 0, 0, 0, 1, 0\n\
                    FILE: f2.fit\nKIND: affine\nMATRIX: 1, 0, 10, 0, 1, 0\n\
                    FILE: f3.fit\nKIND: affine\nMATRIX: 1, 0, 10, 0, 1, 10\n\
                    FILE: f4.fit\nKIND: affine\nMATRIX: -1, 0, 200, 0, -1, 100\n\
                    FILE: f5.fit\nKIND: affine\nMATRIX: -1, 0, 190, 0, -1, 100\n\
                    FILE: f6.fit\nKIND: affine\nMATRIX: -1, 0, 190, 0, -1, 90\n";
        std::fs::write(dir.join("run.sasd"), sasd).expect("the alignment file");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("dither_analysis run.sasd -out=report.txt").expect("the analysis runs");
        let data = out.data.clone().expect("the data");
        assert_eq!(data["frames"], 6);
        assert_eq!(data["n_flip_transitions"], 1);
        assert!(out.messages.iter().any(|m| m.contains("6 frames, RMS offset")), "{out:?}");
        let report = std::fs::read_to_string(dir.join("report.txt")).expect("the report");
        assert!(report.contains("Dither analysis of run.sasd"), "{report}");
        assert!(report.contains("flip transitions       : 1"), "{report}");
        // A file without a transform is refused, and so is an unknown word.
        std::fs::write(dir.join("empty.sasd"), "REF_SHAPE: 10, 10\n").expect("the empty file");
        let err = e.exec_line("dither_analysis empty.sasd").expect_err("no transform");
        assert!(err.to_string().contains("No frame transform found"), "{err}");
        assert!(e.exec_line("dither_analysis run.sasd -plot").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_psb_document_is_written_from_the_image() {
        let dir = scratch("psb");
        let mut e = engine_with(&dir, vec![0.5; 8 * 6 * 3], 8, 6, 3);
        let out = e.exec_line("save_psb doc.psb").expect("the document is saved");
        assert!(out.messages[0].contains("Photoshop large document"), "{out:?}");
        let bytes = std::fs::read(dir.join("doc.psb")).expect("the file");
        assert_eq!(&bytes[..4], b"8BPS");
        assert_eq!(u32::from_be_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]), 6);
        assert_eq!(u32::from_be_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]), 8);
        // Every sample of a mid grey image is 128.
        let pixels = &bytes[40..];
        assert!(pixels.iter().all(|v| *v == 128), "{:?}", &pixels[..8]);
        assert!(e.exec_line("save_psb").is_err());
        assert!(e.exec_line("save_psb a.psb -layers").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_webp_picture_is_written_and_reads_back() {
        let dir = scratch("webp");
        let (w, h) = (24usize, 16usize);
        let data: Vec<f32> = (0..w * h * 3).map(|i| (i % 251) as f32 / 250.0).collect();
        let mut e = engine_with(&dir, data, w, h, 3);
        let out = e.exec_line("save_webp picture.webp -quality=95").expect("the picture is saved");
        assert!(out.messages[0].contains("Saving image"));
        let path = dir.join("picture.webp");
        let bytes = std::fs::read(&path).expect("the file");
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WEBP");
        let decoded = webp::Decoder::new(&bytes).decode().expect("the picture decodes");
        assert_eq!((decoded.width(), decoded.height()), (w as u32, h as u32));
        // A lossless picture comes back with the same values.
        e.exec_line("save_webp exact.webp -lossless").expect("lossless");
        let bytes = std::fs::read(dir.join("exact.webp")).expect("the file");
        let decoded = webp::Decoder::new(&bytes).decode().expect("the picture decodes");
        let original = e.image().unwrap();
        let d = original.data();
        let rgb = decoded.to_image().to_rgb8();
        let raw = rgb.as_raw();
        let mut worst = 0i32;
        for y in 0..h {
            for x in 0..w {
                for ch in 0..3 {
                    let expected = astrot_io::export::float_to_uchar_range(d[ch * w * h + (h - 1 - y) * w + x]) as i32;
                    let got = i32::from(raw[(y * w + x) * 3 + ch]);
                    worst = worst.max((expected - got).abs());
                }
            }
        }
        assert!(worst <= 2, "lossless difference {worst}");
        assert!(e.exec_line("save_webp").is_err());
        assert!(e.exec_line("save_webp a.webp -quality=101").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
