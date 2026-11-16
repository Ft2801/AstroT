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
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
//
// This file is derived from or incorporates code from VeraLux Suite
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.  Original copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use crate::registry::{InfoSource, Param, ParamKind};
use serde_json::Value;

/// Schema of one command's dialog.
#[derive(Debug, Clone, Copy)]
pub struct ParamTable {
    pub command: &'static str,
    /// Word arguments whose parse yields the default canonical parameters.
    pub defaults: &'static str,
    pub params: &'static [Param],
}

/// Float parameter (table helper: one argument per column keeps the tables readable).
#[allow(clippy::too_many_arguments)]
const fn f(
    key: &'static str,
    label: &'static str,
    min: f64,
    max: f64,
    default: f64,
    step: f64,
    decimals: u8,
    tooltip: &'static str,
) -> Param {
    Param { key, label, kind: ParamKind::Float { min, max, default, step, decimals }, tooltip }
}

const fn b(key: &'static str, label: &'static str, default: bool, tooltip: &'static str) -> Param {
    Param { key, label, kind: ParamKind::Bool { default }, tooltip }
}

const fn i(key: &'static str, label: &'static str, min: i64, max: i64, default: i64, tooltip: &'static str) -> Param {
    Param { key, label, kind: ParamKind::Int { min, max, default }, tooltip }
}

/// What `update_key` and `sequpdate_key` do with the keyword: the tag of their operation.
const KEY_OPS: &[(&str, &str)] = &[("set", "Set"), ("delete", "Delete"), ("modify", "Rename"), ("comment", "Comment")];

/// What `boxselect` does with the selection: the tag of its operation.
const SELECT_OPS: &[(&str, &str)] = &[("show", "Show"), ("clear", "Clear"), ("set", "Set")];

const CLIP_MODES: &[(&str, &str)] =
    &[("Clip", "Clip"), ("Rescale", "Rescale"), ("RgbBlend", "RGB Blend"), ("RescaleGlobal", "Global Rescale")];

const GHS_COLOUR: &[(&str, &str)] = &[
    ("Independent", "RGB (Independent)"),
    ("HumanLuminance", "Human Weighted Luminance"),
    ("EvenLuminance", "Even Weighted Luminance"),
    ("Saturation", "Saturation"),
];

/// The combo of the CBE dialog: the three surveys TStar offers, plus the reference on disk that
/// AstroT always accepted.
const HIPS_SURVEYS: &[(&str, &str)] = &[
    ("", "Reference image on disk"),
    ("CDS/P/DSS2/red", "DSS2 red"),
    ("CDS/P/PanSTARRS/DR1/color-z-zg-g", "Pan-STARRS DR1 color"),
    ("CDS/P/unWISE/color-W2-W1W2-W1", "unWISE color"),
];

/// The same without the reference on disk, for the command that only downloads.
const HIPS_ONLY: &[(&str, &str)] = &[
    ("CDS/P/DSS2/red", "DSS2 red"),
    ("CDS/P/PanSTARRS/DR1/color-z-zg-g", "Pan-STARRS DR1 color"),
    ("CDS/P/unWISE/color-W2-W1W2-W1", "unWISE color"),
];

/// The projections `healpix -proj=` can draw.
const SKY_PROJECTIONS: &[(&str, &str)] = &[
    ("aitoff", "Hammer-Aitoff (whole sky)"),
    ("mollweide", "Mollweide (whole sky)"),
    ("car", "Cylindrical (whole sky)"),
    ("tan", "Gnomonic (one field)"),
];

/// How the value of a direction is read from the cells of a sky map.
const MAP_SAMPLING: &[(&str, &str)] = &[("bilinear", "Weighted cells"), ("nearest", "Nearest cell")];

/// The coordinates the drawing of a sky map is written in.
const MAP_FRAMES: &[(&str, &str)] = &[("map", "The frame of the map"), ("gal", "Galactic"), ("eq", "Equatorial")];

const GHS_MODE: &[(&str, &str)] = &[
    ("PayneNormal", "Generalized Hyperbolic Stretch"),
    ("PayneInverse", "Inverse GHS"),
    ("Asinh", "ArcSinh Stretch"),
    ("InvAsinh", "Inverse ArcSinh"),
];

/// The modes of `star_recomposition -mode=`, numbered as the command stores them.
const GHS_MODE_INDEX: &[(i64, &str)] =
    &[(0, "Generalized Hyperbolic Stretch"), (1, "Inverse GHS"), (2, "Linear"), (3, "ArcSinh Stretch"), (4, "Inverse ArcSinh")];

/// The colour methods of `star_recomposition -color=`.
const GHS_COLOUR_INDEX: &[(i64, &str)] =
    &[(0, "RGB (Independent)"), (1, "Human Weighted Luminance"), (2, "Even Weighted Luminance"), (3, "Saturation")];

/// The blendings of `star_recomposition -clip=`.
const GHS_CLIP_INDEX: &[(i64, &str)] = &[(0, "Clip"), (1, "Rescale"), (2, "RGB Blend"), (3, "Global Rescale")];

const fn text(key: &'static str, label: &'static str, default: &'static str, multiline: bool, tooltip: &'static str) -> Param {
    Param { key, label, kind: ParamKind::Text { default, multiline }, tooltip }
}

const fn view(key: &'static str, label: &'static str, optional: bool, tooltip: &'static str) -> Param {
    Param { key, label, kind: ParamKind::View { optional }, tooltip }
}

const fn path(key: &'static str, label: &'static str, optional: bool, tooltip: &'static str) -> Param {
    Param { key, label, kind: ParamKind::Path { optional }, tooltip }
}

const SLAP_PALETTES: &[(&str, &str)] = &[
    ("White Light Solar (warm yellow)", "White Light Solar"),
    ("Hα Solar (deep red)", "Ha Solar"),
    ("Ca-K Solar (violet)", "Ca-K Solar"),
    ("He I 10830 (teal)", "He I 10830"),
    ("Lunar (natural grey)", "Lunar natural"),
    ("Lunar (false colour)", "Lunar false colour"),
    ("Planetary (natural)", "Planetary natural"),
    ("Jupiter (warm)", "Jupiter"),
    ("Mars (rust)", "Mars"),
];

const SLAP_RECIPES: &[(&str, &str)] = &[
    ("SLaP - Solar Surface", "Solar Surface"),
    ("SLaP - Solar Surface + Prominence", "Solar Surface + Prominence"),
    ("SLaP - Solar Prominence Only", "Solar Prominence Only"),
    ("SLaP - Lunar", "Lunar"),
    ("SLaP - Planetary", "Planetary"),
];

const SLAP_MODES: &[(&str, &str)] = &[
    ("Solar - Surface", "Solar Surface"),
    ("Solar - Surface + Prominence", "Solar Surface + Prominence"),
    ("Solar - Prominence Only", "Solar Prominence Only"),
    ("Lunar", "Lunar"),
    ("Planetary", "Planetary"),
];

const SIGNATURE_ANCHORS: &[(&str, &str)] = &[
    ("top_left", "Top Left"),
    ("top_center", "Top Center"),
    ("top_right", "Top Right"),
    ("middle_left", "Middle Left"),
    ("center", "Center"),
    ("middle_right", "Middle Right"),
    ("bottom_left", "Bottom Left"),
    ("bottom_center", "Bottom Center"),
    ("bottom_right", "Bottom Right"),
];

const PALETTES: &[(&str, &str)] = &[
    ("SHO", "SHO"),
    ("HOO", "HOO"),
    ("HSO", "HSO"),
    ("HOS", "HOS"),
    ("OSS", "OSS"),
    ("OHH", "OHH"),
    ("OSH", "OSH"),
    ("OHS", "OHS"),
    ("HSS", "HSS"),
    ("Realistic1", "Realistic1"),
    ("Realistic2", "Realistic2"),
    ("Foraxx", "Foraxx"),
];

/// The 18 palettes of the unified Perfect Palette Picker (every engine palette, alphabetical).
const FULL_PALETTES: &[(&str, &str)] = &[
    ("Dynamic Inverse", "Dynamic Inverse"),
    ("Foraxx", "Foraxx"),
    ("HHO", "HHO"),
    ("HOO", "HOO"),
    ("HOS", "HOS"),
    ("HSO", "HSO"),
    ("HSS", "HSS"),
    ("OHH", "OHH"),
    ("OHS", "OHS"),
    ("OOS", "OOS"),
    ("OSH", "OSH"),
    ("OSS", "OSS"),
    ("SHH", "SHH"),
    ("SHO", "SHO"),
    ("SOH", "SOH"),
    ("SOO", "SOO"),
    ("Realistic1", "Realistic1"),
    ("Realistic2", "Realistic2"),
];

const RECOMBINE_SPACES: &[(i64, &str)] = &[(0, "HSL (Hue-Saturation-Lightness)"), (1, "HSV (Hue-Saturation-Value)"), (2, "CIE L*a*b*")];

/// The nine modes of the blending window, by the word the parser reads.
const BLEND_MODES: &[(&str, &str)] = &[
    ("normal", "Normal"),
    ("multiply", "Multiply"),
    ("screen", "Screen"),
    ("overlay", "Overlay"),
    ("add", "Add"),
    ("subtract", "Subtract"),
    ("difference", "Difference"),
    ("softlight", "Soft Light"),
    ("spot_heal", "-x={x} -y={y} -radius={radius} -feather={feather} -opacity={opacity} -channels={channels}"),
    ("hardlight", "Hard Light"),
];

/// The channel the blend is limited to.
const BLEND_CHANNELS: &[(&str, &str)] = &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("all", "All / RGB")];

const NBN_SCENARIOS: &[(i64, &str)] = &[(0, "SHO"), (1, "HSO"), (2, "HOS"), (3, "HOO")];
const NBN_MODES: &[(i64, &str)] = &[(1, "Non-linear (Mode=1)"), (0, "Linear (Mode=0)")];
const NBN_LIGHTNESS: &[(i64, &str)] = &[(0, "Off (0)"), (1, "Original (1)"), (2, "Ha (2)"), (3, "SII (3)"), (4, "OIII (4)")];
const NBN_BLENDMODES: &[(i64, &str)] = &[(0, "Screen"), (1, "Add"), (2, "Linear Dodge"), (3, "Normal")];
/// TStar Align Channels: the channel the two others are registered against.
const ALIGN_CHANNELS: &[(i64, &str)] = &[(0, "Red"), (1, "Green"), (2, "Blue")];
/// TStar Blink Comparator: the three modes of `JSBlinkComparatorProcess`.
const BLINK_MODES: &[(i64, &str)] = &[(0, "Difference"), (1, "Absolute difference"), (2, "Ratio")];

/// TStar GraXpertDialog: the AI model of the denoising pass.
/// the engine NBExtractDialog: the two ways of extracting the lines.
const NBEXTRACT_MODES: &[(&str, &str)] = &[("nnls", "Least squares (NNLS)"), ("regularized", "Blended with the raw channel")];

/// the engine ImageCombineDialog: the nine blends of the combo box, in its order.
const COMBINE_MODE_LIST: &[(&str, &str)] = &[
    ("Average", "Average"),
    ("Add", "Add"),
    ("Subtract", "Subtract"),
    ("Blend", "Blend"),
    ("Multiply", "Multiply"),
    ("Divide", "Divide"),
    ("Screen", "Screen"),
    ("Overlay", "Overlay"),
    ("Difference", "Difference"),
];

/// the engine AddStarsDialog: the two blends of its combo box.
const ADD_STARS_MODE_LIST: &[(&str, &str)] = &[("Add", "Add"), ("Screen", "Screen")];

const GRAXPERT_AI_VERSIONS: &[(&str, &str)] = &[("Latest (auto)", "Latest (auto)"), ("3.0.2", "3.0.2"), ("2.0.0", "2.0.0")];

/// TStar CosmicClarityDialog: the four processing modes of the combo box.
const COSMIC_MODES: &[(i64, &str)] = &[(0, "Sharpen"), (1, "Denoise"), (2, "Both"), (3, "Super Resolution"), (4, "Satellite Removal")];

/// SASPro CosmicClaritySatelliteDialog: the trails removed from the colour image or its luminance.
const COSMIC_SAT_MODES: &[(&str, &str)] = &[("full", "Full"), ("luminance", "Luminance")];

/// TStar CosmicClarityDialog: what the sharpening acts upon.
const COSMIC_SHARPEN_MODES: &[(&str, &str)] =
    &[("Both", "Both"), ("Stellar Only", "Stellar Only"), ("Non-Stellar Only", "Non-Stellar Only")];

/// TStar CosmicClarityDialog: the denoising mode, full colour or luminance only.
const COSMIC_DENOISE_MODES: &[(&str, &str)] = &[("full", "full"), ("luminance", "luminance")];

/// TStar CosmicClarityDialog: the super-resolution factors of the combo box.
const COSMIC_SCALES: &[(&str, &str)] = &[("2x", "2x"), ("3x", "3x"), ("4x", "4x")];

/// TStar RARDialog: the execution providers of the combo box.
const RAR_PROVIDERS: &[(&str, &str)] = &[("CPU", "CPU"), ("CUDA", "CUDA"), ("DirectML", "DirectML")];

const fn ichoice(key: &'static str, label: &'static str, options: &'static [(i64, &'static str)], default: i64) -> Param {
    Param { key, label, kind: ParamKind::IntChoice { options, default }, tooltip: "" }
}

/// The bands of the magnitude tool, with their label.
const BANDS: &[(&str, &str)] = &[("L", "L (reads V)"), ("R", "R"), ("G", "G (reads V)"), ("B", "B")];

/// The nine anchors of the engine Resize Canvas dialog.
const CANVAS_ANCHORS: &[(&str, &str)] = &[
    ("top-left", "Top left"),
    ("top", "Top"),
    ("top-right", "Top right"),
    ("left", "Left"),
    ("center", "Center"),
    ("right", "Right"),
    ("bottom-left", "Bottom left"),
    ("bottom", "Bottom"),
    ("bottom-right", "Bottom right"),
];

/// TStar DebayerDialog pattern combo (item data in the engine's pattern names).
const DEBAYER_PATTERNS: &[(&str, &str)] =
    &[("auto", "Auto (from header)"), ("RGGB", "RGGB"), ("BGGR", "BGGR"), ("GRBG", "GRBG"), ("GBRG", "GBRG")];

/// TStar DebayerDialog's two methods, in its order. These are TStar's own edge-aware and
/// bilinear kernels, not the similarly named the engine/librtprocess demosaicers.
const DEBAYER_METHODS: &[(&str, &str)] = &[("edge", "Edge-aware"), ("bilinear", "Bilinear")];

/// VeraLux Alchemy `QUANTUM_COEFFS`, in the order of the script.
const VERALUX_SENSORS: &[(&str, &str)] = &[
    ("Generic OSC", "Generic OSC"),
    ("Sony IMX071", "Sony IMX071"),
    ("Sony IMX178", "Sony IMX178"),
    ("Sony IMX183", "Sony IMX183"),
    ("Sony IMX193", "Sony IMX193"),
    ("Sony IMX224", "Sony IMX224"),
    ("Sony IMX269", "Sony IMX269"),
    ("Sony IMX294", "Sony IMX294"),
    ("Sony IMX385", "Sony IMX385"),
    ("Sony IMX410", "Sony IMX410"),
    ("Sony IMX415", "Sony IMX415"),
    ("Sony IMX455", "Sony IMX455"),
    ("Sony IMX462", "Sony IMX462"),
    ("Sony IMX477", "Sony IMX477"),
    ("Sony IMX482", "Sony IMX482"),
    ("Sony IMX533", "Sony IMX533"),
    ("Sony IMX571", "Sony IMX571"),
    ("Sony IMX585", "Sony IMX585"),
    ("Sony IMX662", "Sony IMX662"),
    ("Sony IMX676", "Sony IMX676"),
    ("Sony IMX678", "Sony IMX678"),
    ("Sony IMX715", "Sony IMX715"),
    ("Canon EOS 1D Mark III", "Canon EOS 1D Mark III"),
    ("Canon EOS 20D", "Canon EOS 20D"),
    ("Canon EOS 300D", "Canon EOS 300D"),
    ("Canon EOS 40D", "Canon EOS 40D"),
    ("Canon EOS 500D", "Canon EOS 500D"),
    ("Canon EOS 50D", "Canon EOS 50D"),
    ("Canon EOS 600D", "Canon EOS 600D"),
    ("Canon EOS 60D", "Canon EOS 60D"),
    ("Nikon D200", "Nikon D200"),
    ("Nikon D3", "Nikon D3"),
    ("Nikon D3X", "Nikon D3X"),
    ("Nikon D300s", "Nikon D300s"),
    ("Nikon D40", "Nikon D40"),
    ("Nikon D50", "Nikon D50"),
    ("Nikon D5100", "Nikon D5100"),
    ("Nikon D700", "Nikon D700"),
    ("Nikon D7200", "Nikon D7200"),
    ("Nikon D80", "Nikon D80"),
    ("Nikon D90", "Nikon D90"),
    ("Fujifilm X-Trans 5 HR", "Fujifilm X-Trans 5 HR"),
    ("Samsung ISOCELL", "Samsung ISOCELL"),
    ("ZWO Seestar S30", "ZWO Seestar S30"),
    ("ZWO Seestar S50", "ZWO Seestar S50"),
];

/// VeraLux `SENSOR_PROFILES` (database v2.2), in the order of the script.
const VERALUX_HMS_SPACES: &[(&str, &str)] = &[
    ("Rec.709 (Recommended)", "Rec.709 (Recommended)"),
    ("Sony IMX571 (ASI2600/QHY268)", "Sony IMX571 (ASI2600/QHY268)"),
    ("Sony IMX455 (ASI6200/QHY600)", "Sony IMX455 (ASI6200/QHY600)"),
    ("Sony IMX410 (ASI2400)", "Sony IMX410 (ASI2400)"),
    ("Sony IMX269 (Altair/ToupTek)", "Sony IMX269 (Altair/ToupTek)"),
    ("Sony IMX294 (ASI294)", "Sony IMX294 (ASI294)"),
    ("Sony IMX533 (ASI533)", "Sony IMX533 (ASI533)"),
    ("Sony IMX676 (ASI676)", "Sony IMX676 (ASI676)"),
    ("Sony IMX585 (ASI585) - STARVIS 2", "Sony IMX585 (ASI585) - STARVIS 2"),
    ("Sony IMX662 (ASI662) - STARVIS 2", "Sony IMX662 (ASI662) - STARVIS 2"),
    ("Sony IMX678 (ASI678) - STARVIS 2", "Sony IMX678 (ASI678) - STARVIS 2"),
    ("Sony IMX462 (ASI462)", "Sony IMX462 (ASI462)"),
    ("Sony IMX715 (ASI715)", "Sony IMX715 (ASI715)"),
    ("Sony IMX482 (ASI482)", "Sony IMX482 (ASI482)"),
    ("Sony IMX183 (ASI183)", "Sony IMX183 (ASI183)"),
    ("Sony IMX178 (ASI178)", "Sony IMX178 (ASI178)"),
    ("Sony IMX224 (ASI224)", "Sony IMX224 (ASI224)"),
    ("Canon EOS (Modern - 60D/600D/500D)", "Canon EOS (Modern - 60D/600D/500D)"),
    ("Canon EOS (Legacy - 300D/40D/20D)", "Canon EOS (Legacy - 300D/40D/20D)"),
    ("Nikon DSLR (Modern - D5100/D7200)", "Nikon DSLR (Modern - D5100/D7200)"),
    ("Nikon DSLR (Legacy - D3/D300/D90)", "Nikon DSLR (Legacy - D3/D300/D90)"),
    ("Fujifilm X-Trans 5 HR", "Fujifilm X-Trans 5 HR"),
    ("Panasonic MN34230 (ASI1600)", "Panasonic MN34230 (ASI1600)"),
    ("ZWO Seestar S50", "ZWO Seestar S50"),
    ("ZWO Seestar S30", "ZWO Seestar S30"),
    ("Narrowband HOO", "Narrowband HOO"),
    ("Narrowband SHO", "Narrowband SHO"),
];

/// The `SENSOR_PROFILES` of VeraLux StarComposer, in the order of the script.
const VERALUX_SC_SPACES: &[(&str, &str)] = &[
    ("Rec.709 (Recommended)", "Rec.709 (Recommended)"),
    ("Sony IMX571 (ASI2600/QHY268)", "Sony IMX571 (ASI2600/QHY268)"),
    ("Sony IMX533 (ASI533)", "Sony IMX533 (ASI533)"),
    ("Sony IMX455 (ASI6200/QHY600)", "Sony IMX455 (ASI6200/QHY600)"),
    ("Sony IMX410 (ASI2400)", "Sony IMX410 (ASI2400)"),
    ("Sony IMX269 (Altair/ToupTek)", "Sony IMX269 (Altair/ToupTek)"),
    ("Sony IMX294 (ASI294)", "Sony IMX294 (ASI294)"),
    ("Sony IMX676 (ASI676)", "Sony IMX676 (ASI676)"),
    ("Sony IMX183 (ASI183)", "Sony IMX183 (ASI183)"),
    ("Sony IMX178 (ASI178)", "Sony IMX178 (ASI178)"),
    ("Sony IMX224 (ASI224)", "Sony IMX224 (ASI224)"),
    ("Sony IMX585 (ASI585) - STARVIS 2", "Sony IMX585 (ASI585) - STARVIS 2"),
    ("Sony IMX662 (ASI662) - STARVIS 2", "Sony IMX662 (ASI662) - STARVIS 2"),
    ("Sony IMX678 (ASI678) - STARVIS 2", "Sony IMX678 (ASI678) - STARVIS 2"),
    ("Sony IMX715 (ASI715) - STARVIS 2", "Sony IMX715 (ASI715) - STARVIS 2"),
    ("Sony IMX462 (ASI462)", "Sony IMX462 (ASI462)"),
    ("Sony IMX482 (ASI482)", "Sony IMX482 (ASI482)"),
    ("Panasonic MN34230 (ASI1600/QHY163)", "Panasonic MN34230 (ASI1600/QHY163)"),
    ("Canon EOS (Modern - 60D/600D/500D)", "Canon EOS (Modern - 60D/600D/500D)"),
    ("Canon EOS (Legacy - 300D/40D/20D)", "Canon EOS (Legacy - 300D/40D/20D)"),
    ("Nikon DSLR (Modern - D5100/D7200)", "Nikon DSLR (Modern - D5100/D7200)"),
    ("Nikon DSLR (Legacy - D3/D300/D90)", "Nikon DSLR (Legacy - D3/D300/D90)"),
    ("Fujifilm X-Trans 5 HR", "Fujifilm X-Trans 5 HR"),
    ("ZWO Seestar S50", "ZWO Seestar S50"),
    ("ZWO Seestar S30", "ZWO Seestar S30"),
    ("Narrowband HOO", "Narrowband HOO"),
    ("Narrowband SHO", "Narrowband SHO"),
];

const VERALUX_HMS_MODES: &[(&str, &str)] = &[("ready_to_use", "Ready-to-Use (Standard Polish)"), ("scientific", "Scientific (Pure HDR)")];

pub(crate) const TABLES: &[ParamTable] = &[
    // TStar DebayerDialog ("Debayer", 350x200): Bayer Pattern and Interpolation Method combos.
    ParamTable {
        command: "debayer",
        defaults: "-pattern=auto -method=edge",
        params: &[
            Param {
                key: "pattern",
                label: "Bayer Pattern",
                kind: ParamKind::Choice { options: DEBAYER_PATTERNS, default: "auto" },
                tooltip: "",
            },
            // TStar DebayerDialog: the read-only "Detected:" label beside the pattern combo.
            Param {
                key: "detected",
                label: "Detected",
                kind: ParamKind::Info { source: InfoSource::BayerPattern },
                tooltip: "Bayer pattern found in the header keywords (BAYERPAT, BAYERPATN, BAYER_PATTERN, BAYERPATTERN, CFAPATTERN, CFA_PATTERN, COLORTYPE)",
            },
            Param {
                key: "method",
                label: "Interpolation Method",
                kind: ParamKind::Choice { options: DEBAYER_METHODS, default: "edge" },
                tooltip: "AstroT edge-aware or AstroT bilinear interpolation",
            },
        ],
    },
    // TStar RecombineLuminanceDialog ("Recombine Luminance", sub->resize(450, 200)): luminance
    // source view
    // colour space combo
    // Blend slider 0..100 (/100, default 100).
    ParamTable {
        command: "recombine_luminance",
        defaults: "luminance",
        params: &[
            view("file", "Luminance Source:", false, ""),
            ichoice("colorspace", "Color Space:", RECOMBINE_SPACES, 0),
            f("blend", "Blend:", 0.0, 1.0, 1.0, 0.01, 2, ""),
        ],
    },
    // TStar ImageBlendingDialog ("Image Blending", 1000x600): the current view is the base image;
    // top view
    // mono-top channel
    // mode
    // Opacity 0..100 (/100)
    // Low/High Range 0..1000 (/1000)

    // TStar NarrowbandNormalizationDialog ("Narrowband Normalization", 1100x600): narrowband
    // channels
    // scenario
    // mode
    // lightness
    // slider/spin rows (createSliderSpinRow ranges and
    // defaults)
    // blend mode and SCNR (checked). The result opens as a new view ("Push as New View").
    ParamTable {
        command: "nb_normalization",
        defaults: "-ha=ha -oiii=oiii -sii=sii",
        params: &[
            view("ha", "Ha", false, "Load Ha..."),
            view("oiii", "OIII", false, "Load OIII..."),
            view("sii", "SII", true, "Load SII... (not used by HOO)"),
            ichoice("scenario", "Scenario:", NBN_SCENARIOS, 0),
            ichoice("mode", "Mode:", NBN_MODES, 1),
            ichoice("lightness", "Lightness:", NBN_LIGHTNESS, 0),
            f("blackpoint", "Blackpoint (Min -> Med):", 0.0, 1.0, 0.25, 0.01, 3, ""),
            f("hlrecover", "HL Recover:", 0.5, 2.0, 1.0, 0.01, 3, ""),
            f("hlreduct", "HL Reduction:", 0.5, 2.0, 1.0, 0.01, 3, ""),
            f("brightness", "Brightness:", 0.5, 2.0, 1.0, 0.01, 3, ""),
            ichoice("blendmode", "Blend Mode:", NBN_BLENDMODES, 0),
            f("hablend", "Ha Blend:", 0.0, 1.0, 0.6, 0.01, 3, ""),
            f("oiiiboost", "OIII Boost:", 0.5, 2.0, 1.0, 0.01, 3, "SHO, HSO and HOS"),
            f("siiboost", "SII Boost:", 0.5, 2.0, 1.0, 0.01, 3, ""),
            f("oiiiboost2", "OIII Boost:", 0.5, 2.0, 1.0, 0.01, 3, "HOO"),
            b("scnr", "SCNR (reduce green cast)", true, ""),
        ],
    },
    // the engine jsonmetadata: the header records and the statistics of the channels of a FITS file.
    ParamTable {
        command: "jsonmetadata",
        defaults: "mono",
        params: &[
            view("file", "Image:", false, ""),
            text("out", "JSON file (empty: the name of the image):", "", false, "The `-out=` of the command"),
            b("nostats", "Without statistics", false, "Write the header only"),
            b("stats_from_loaded", "Statistics of the loaded image", false, "Instead of the ones of the file"),
        ],
    },
    // the engine Swap R/B: no parameter
    // the operation is the exchange of the two planes.
    ParamTable { command: "swap_rb", defaults: "", params: &[] },
    // the engine Mono to RGB: no parameter
    // the operation is the repetition of the only plane.
    ParamTable { command: "mono_to_rgb", defaults: "", params: &[] },
    // TStar NBtoRGBStarsDialog ("NB \u{2192} RGB Stars", 900x520): Ha
    // OIII
    // SII and OSC star
    // layers
    // Ha:OIII ratio 0..100 (/100, default 30)
    // Enable star stretch (checked)
    // Stretch
    // factor 0..800 (/100, default 500)
    // Saturation 0..300 (/100, default 100). SCNR is always
    // applied (params.applySCNR = true). The result opens as a new view.
    ParamTable {
        command: "nb_rgb_stars",
        defaults: "-ha=ha -oiii=oiii",
        params: &[
            view("ha", "Ha", true, "Load Ha..."),
            view("oiii", "OIII", true, "Load OIII..."),
            view("sii", "SII", true, "Load SII (optional)..."),
            view("osc", "OSC", true, "Load OSC stars (optional)..."),
            f("ratio", "Ha:OIII ratio", 0.0, 1.0, 0.30, 0.01, 2, ""),
            b("stretch", "Enable star stretch", true, ""),
            f("factor", "Stretch factor", 0.0, 8.0, 5.0, 0.01, 2, ""),
            f("saturation", "Saturation", 0.0, 3.0, 1.0, 0.01, 2, ""),
        ],
    },
    // TStar PerfectPaletteDialog ("Perfect Palette Picker", 1000x650): the Ha / OIII / SII
    // views
    // the palette grid (12 palettes)
    // intensities 0..2 (slider /100)
    // Auto Stretch
    // Channels and Strength 0.10..0.50 (slider /100, default 0.25). Result in a new view.
    ParamTable {
        command: "perfect_palette",
        defaults: "-oiii=oiii -ha=ha",
        params: &[
            view("ha", "Ha", true, "Load Ha..."),
            view("oiii", "OIII", false, "Load OIII..."),
            view("sii", "SII", true, "Load SII..."),
            Param { key: "palette", label: "Palette", kind: ParamKind::Choice { options: PALETTES, default: "SHO" }, tooltip: "" },
            f("hafactor", "Ha", 0.0, 2.0, 1.0, 0.01, 2, "Intensities"),
            f("oiiifactor", "OIII", 0.0, 2.0, 1.0, 0.01, 2, "Intensities"),
            f("siifactor", "SII", 0.0, 2.0, 1.0, 0.01, 2, "Intensities"),
            b("stretch", "Auto Stretch Channels", true, "Automatically stretch linear data to non-linear for preview/result."),
            f("target", "Strength", 0.10, 0.50, 0.25, 0.01, 2, "Target median of the statistical stretch"),
        ],
    },
    // TStar PixelMathDialog ("Pixel Math (Pro)", 720x520): expression editor and rescale.
    // TStar ArcsinhStretchDialog: stretch factor 0..1000
    // black point 0..0.2
    // human luminance.
    ParamTable {
        command: "asinh",
        defaults: "1",
        params: &[
            f("beta", "Stretch factor", 1.0, 1000.0, 1.0, 0.1, 1, "Controls the degree of non-linearity applied."),
            f("offset", "Black Point", 0.0, 0.2, 0.0, 0.00001, 5, "Constant offset subtracted from the image before stretching."),
            b(
                "human_luminance",
                "Human-weighted luminance",
                false,
                "For colour images, weight the luminance channel using human eye sensitivity.",
            ),
            Param {
                key: "clip_mode",
                label: "Clip Mode",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "",
            },
        ],
    },
    // TStar GHSDialog (raw D, TStar semantics).
    ParamTable {
        command: "ghs",
        defaults: "-D=0 -B=0 -SP=0",
        params: &[
            Param { key: "stretch", label: "Mode", kind: ParamKind::Choice { options: GHS_MODE, default: "PayneNormal" }, tooltip: "" },
            Param { key: "colour", label: "Color", kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" }, tooltip: "" },
            f("d", "Stretch (D)", 0.0, 10.0, 0.0, 0.01, 2, "Strength of the stretch."),
            f("b", "Local Intensity (B)", -5.0, 15.0, 0.0, 0.01, 2, "Focus of the stretch around the symmetry point."),
            f("sp", "Symmetry (SP)", 0.0, 1.0, 0.0, 0.001, 4, "Intensity around which the stretch is centred."),
            f("lp", "Shadow Protection (LP)", 0.0, 1.0, 0.0, 0.001, 4, "Below this level the stretch is linear."),
            f("hp", "Highlight Protection (HP)", 0.0, 1.0, 1.0, 0.001, 4, "Above this level the stretch is linear."),
            f("bp", "Black Point (BP)", 0.0, 0.3, 0.0, 0.0001, 5, "Black point applied before the stretch."),
            Param { key: "clip", label: "Clip Mode", kind: ParamKind::Choice { options: CLIP_MODES, default: "Clip" }, tooltip: "" },
            b("channel_red", "Red", true, "Include the red channel in the stretch."),
            b("channel_green", "Green", true, "Include the green channel in the stretch."),
            b("channel_blue", "Blue", true, "Include the blue channel in the stretch."),
        ],
    },
    // TStar RawEditorDialog (Light and Color): every control of the eleven sections.
    ParamTable {
        command: "raw_editor",
        defaults: "",
        params: &[
            f("exposure", "Exposure", -5.0, 5.0, 0.0, 0.01, 2, "Linear EV shift."),
            f("brightness", "Brightness", -6.25, 6.25, 0.0, 0.01, 2, "Filmic midtone brightness."),
            f("contrast", "Contrast", -1.0, 1.0, 0.0, 0.01, 2, "S-curve contrast."),
            f("highlights", "Highlights", -0.8333, 0.8333, 0.0, 0.01, 4, "Highlight recovery (negative) or boost."),
            f("shadows", "Shadows", -0.8333, 0.8333, 0.0, 0.01, 4, "Shadow lift or crush."),
            f("whites", "Whites", -3.3333, 3.3333, 0.0, 0.01, 4, "White point shift."),
            f("blacks", "Blacks", -1.4286, 1.4286, 0.0, 0.01, 4, "Black point shift."),
            f("temperature", "Temperature", -1.0, 1.0, 0.0, 0.01, 2, "Blue-orange white balance axis."),
            f("tint", "Tint", -1.0, 1.0, 0.0, 0.01, 2, "Green-magenta white balance axis."),
            f("saturation", "Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Global saturation."),
            f("vibrance", "Vibrance", -1.0, 1.0, 0.0, 0.01, 2, "Skin-aware saturation."),
            f("red_hue", "Red Hue", -1.0, 1.0, 0.0, 0.01, 2, "Red channel hue shift."),
            f("green_hue", "Green Hue", -1.0, 1.0, 0.0, 0.01, 2, "Green channel hue shift."),
            f("blue_hue", "Blue Hue", -1.0, 1.0, 0.0, 0.01, 2, "Blue channel hue shift."),
            f("red_sat", "Red Sat", -1.0, 1.0, 0.0, 0.01, 2, "Red channel saturation."),
            f("green_sat", "Green Sat", -1.0, 1.0, 0.0, 0.01, 2, "Green channel saturation."),
            f("blue_sat", "Blue Sat", -1.0, 1.0, 0.0, 0.01, 2, "Blue channel saturation."),
            f("shadows_tint", "Shadows Tint", -1.0, 1.0, 0.0, 0.01, 2, "Warm or cool cast in the shadows."),
            f("shadows_hue", "Grading Shadows Hue", 0.0, 360.0, 0.0, 1.0, 1, "Shadow zone tint hue."),
            f("shadows_sat", "Grading Shadows Saturation", 0.0, 1.0, 0.0, 0.01, 2, "Shadow zone tint strength."),
            f("shadows_lum", "Grading Shadows Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Shadow zone luminance offset."),
            f("midtones_hue", "Grading Midtones Hue", 0.0, 360.0, 0.0, 1.0, 1, "Midtone zone tint hue."),
            f("midtones_sat", "Grading Midtones Saturation", 0.0, 1.0, 0.0, 0.01, 2, "Midtone zone tint strength."),
            f("midtones_lum", "Grading Midtones Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Midtone zone luminance offset."),
            f("highlights_hue", "Grading Highlights Hue", 0.0, 360.0, 0.0, 1.0, 1, "Highlight zone tint hue."),
            f("highlights_sat", "Grading Highlights Saturation", 0.0, 1.0, 0.0, 0.01, 2, "Highlight zone tint strength."),
            f("highlights_lum", "Grading Highlights Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Highlight zone luminance offset."),
            f("grading_blending", "Grading Blending", 0.0, 1.0, 1.0, 0.01, 2, "Feather between the grading zones."),
            f("grading_balance", "Grading Balance", -1.0, 1.0, 0.0, 0.01, 2, "Shadow and highlight balance."),
            f("hsl_red_hue", "HSL Red Hue", -30.0, 30.0, 0.0, 0.1, 1, "Hue rotation of the red band."),
            f("hsl_red_sat", "HSL Red Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Saturation of the red band."),
            f("hsl_red_lum", "HSL Red Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Luminance of the red band."),
            f("hsl_orange_hue", "HSL Orange Hue", -30.0, 30.0, 0.0, 0.1, 1, "Hue rotation of the orange band."),
            f("hsl_orange_sat", "HSL Orange Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Saturation of the orange band."),
            f("hsl_orange_lum", "HSL Orange Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Luminance of the orange band."),
            f("hsl_yellow_hue", "HSL Yellow Hue", -30.0, 30.0, 0.0, 0.1, 1, "Hue rotation of the yellow band."),
            f("hsl_yellow_sat", "HSL Yellow Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Saturation of the yellow band."),
            f("hsl_yellow_lum", "HSL Yellow Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Luminance of the yellow band."),
            f("hsl_green_hue", "HSL Green Hue", -30.0, 30.0, 0.0, 0.1, 1, "Hue rotation of the green band."),
            f("hsl_green_sat", "HSL Green Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Saturation of the green band."),
            f("hsl_green_lum", "HSL Green Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Luminance of the green band."),
            f("hsl_aqua_hue", "HSL Aqua Hue", -30.0, 30.0, 0.0, 0.1, 1, "Hue rotation of the aqua band."),
            f("hsl_aqua_sat", "HSL Aqua Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Saturation of the aqua band."),
            f("hsl_aqua_lum", "HSL Aqua Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Luminance of the aqua band."),
            f("hsl_blue_hue", "HSL Blue Hue", -30.0, 30.0, 0.0, 0.1, 1, "Hue rotation of the blue band."),
            f("hsl_blue_sat", "HSL Blue Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Saturation of the blue band."),
            f("hsl_blue_lum", "HSL Blue Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Luminance of the blue band."),
            f("hsl_purple_hue", "HSL Purple Hue", -30.0, 30.0, 0.0, 0.1, 1, "Hue rotation of the purple band."),
            f("hsl_purple_sat", "HSL Purple Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Saturation of the purple band."),
            f("hsl_purple_lum", "HSL Purple Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Luminance of the purple band."),
            f("hsl_magenta_hue", "HSL Magenta Hue", -30.0, 30.0, 0.0, 0.1, 1, "Hue rotation of the magenta band."),
            f("hsl_magenta_sat", "HSL Magenta Saturation", -1.0, 1.0, 0.0, 0.01, 2, "Saturation of the magenta band."),
            f("hsl_magenta_lum", "HSL Magenta Luminance", -1.0, 1.0, 0.0, 0.01, 2, "Luminance of the magenta band."),
            f("sharpness", "Sharpness", 0.0, 1.0, 0.0, 0.01, 2, "Fine detail local contrast."),
            f("clarity", "Clarity", -1.0, 1.0, 0.0, 0.01, 2, "Midtone local contrast."),
            f("structure", "Structure", -1.0, 1.0, 0.0, 0.01, 2, "Broad local contrast."),
            f("dehaze", "Dehaze", -1.0, 1.0, 0.0, 0.01, 2, "Atmospheric haze removal or addition."),
            f("luma_nr", "Luminance NR", 0.0, 1.0, 0.0, 0.01, 2, "Reserved: recorded, not applied."),
            f("color_nr", "Color NR", 0.0, 1.0, 0.0, 0.01, 2, "Reserved: recorded, not applied."),
            f("ca_red_cyan", "CA Red-Cyan", -0.01, 0.01, 0.0, 0.0001, 4, "Radial red channel shift."),
            f("ca_blue_yellow", "CA Blue-Yellow", -0.01, 0.01, 0.0, 0.0001, 4, "Radial blue channel shift."),
            f("vignette_amount", "Vignette Amount", -1.0, 1.0, 0.0, 0.01, 2, "Corner darkening (negative) or brightening."),
            f("vignette_midpoint", "Vignette Midpoint", 0.0, 1.0, 0.5, 0.01, 2, "Transition midpoint."),
            f("vignette_roundness", "Vignette Roundness", 0.0, 1.0, 0.0, 0.01, 2, "Shape roundness."),
            f("vignette_feather", "Vignette Feather", 0.0, 1.0, 0.5, 0.01, 2, "Edge softness."),
            f("grain_amount", "Grain Amount", 0.0, 1.0, 0.0, 0.01, 2, "Grain intensity."),
            f("grain_size", "Grain Size", 0.1, 5.0, 1.0, 0.01, 2, "Grain scale."),
            f("grain_roughness", "Grain Roughness", 0.0, 1.0, 0.5, 0.01, 2, "Mix of the two noise octaves."),
            text("luma_curve", "Luma Curve", "0,0,255,255", false, "Control points x,y in 0..255."),
            text("red_curve", "Red Curve", "0,0,255,255", false, "Control points x,y in 0..255."),
            text("green_curve", "Green Curve", "0,0,255,255", false, "Control points x,y in 0..255."),
            text("blue_curve", "Blue Curve", "0,0,255,255", false, "Control points x,y in 0..255."),
        ],
    },
    // TStar AstroSpikeDialog controls.
    ParamTable {
        command: "astrospike",
        defaults: "",
        params: &[
            f("threshold", "Threshold", 1.0, 100.0, 80.0, 1.0, 0, "Brightness cutoff of the star filter."),
            f("star_amount", "Star Amount %", 0.0, 100.0, 100.0, 1.0, 0, "Percentage of the brightest detected stars to render."),
            f("min_star_size", "Min Star Size", 0.0, 100.0, 0.0, 0.1, 1, "Smallest FWHM radius that receives spikes."),
            f("max_star_size", "Max Star Size", 0.0, 100.0, 100.0, 0.1, 1, "Largest FWHM radius that receives spikes."),
            f("quantity", "Spike Quantity", 2.0, 24.0, 4.0, 1.0, 0, "Number of primary rays."),
            f("length", "Spike Length", 0.0, 1000.0, 300.0, 1.0, 0, "Length scaling factor of the primary rays."),
            f("global_scale", "Global Scale", 0.1, 5.0, 1.0, 0.01, 2, "Size multiplier of every star element."),
            f("angle", "Angle", 0.0, 360.0, 45.0, 1.0, 0, "Base rotation of the primary rays, degrees."),
            f("intensity", "Intensity", 0.0, 1.0, 1.0, 0.01, 2, "Brightness of the star core and primary rays."),
            f("spike_width", "Spike Width", 0.1, 10.0, 1.0, 0.01, 2, "Thickness multiplier of the rays."),
            f(
                "color_saturation",
                "Color Saturation",
                0.0,
                2.0,
                1.0,
                0.01,
                2,
                "Saturation of the sampled star colour, above 1 pushes to full.",
            ),
            f("hue_shift", "Hue Shift", -180.0, 180.0, 0.0, 1.0, 0, "Hue rotation of the star colour, degrees."),
            f("secondary_intensity", "Secondary Intensity", 0.0, 1.0, 0.3, 0.01, 2, "Brightness of the secondary rays."),
            f("secondary_length", "Secondary Length", 0.0, 1000.0, 120.0, 1.0, 0, "Length of the secondary rays."),
            f("secondary_offset", "Secondary Offset", 0.0, 180.0, 45.0, 1.0, 0, "Angular offset of the secondary rays, degrees."),
            f("soft_flare_intensity", "Soft Flare", 0.0, 1.0, 0.2, 0.01, 2, "Opacity of the glow layer."),
            f("soft_flare_size", "Soft Flare Size", 0.0, 100.0, 15.0, 0.1, 1, "Radius multiplier of the glow layer."),
            b("enable_halo", "Halo Ring", false, "Draw a halo ring around the brightest stars."),
            f("halo_intensity", "Halo Intensity", 0.0, 1.0, 0.5, 0.01, 2, "Opacity of the halo ring."),
            f("halo_scale", "Halo Scale", 0.0, 50.0, 5.0, 0.1, 1, "Radius multiplier of the halo ring."),
            f("halo_width", "Halo Width", 0.0, 10.0, 1.0, 0.01, 2, "Width of the halo ring."),
            f("halo_blur", "Halo Blur", 0.0, 5.0, 0.5, 0.01, 2, "Softness of the halo ring."),
            f("halo_saturation", "Halo Saturation", 0.0, 2.0, 1.0, 0.01, 2, "Saturation of the halo colour."),
            b("enable_rainbow", "Rainbow", false, "Draw the chromatic rainbow overlay."),
            b("rainbow_spikes", "Rainbow on Spikes", true, "Apply the rainbow overlay to the primary rays."),
            f("rainbow_intensity", "Rainbow Intensity", 0.0, 1.0, 0.8, 0.01, 2, "Strength of the rainbow overlay."),
            f("rainbow_frequency", "Rainbow Frequency", 0.0, 10.0, 1.0, 0.01, 2, "Hue cycles along the ray."),
            f("rainbow_length", "Rainbow Length", 0.0, 1.0, 0.8, 0.01, 2, "Fraction of the ray covered by the rainbow."),
        ],
    },
    // TStar HeaderEditorDialog: the Set row (keyword, value, comment) and Delete Selected.
    ParamTable {
        command: "header_edit",
        defaults: "-key= -value=",
        params: &[
            text("key", "Keyword", "", false, "FITS keyword, upper-cased, at most eight characters"),
            text("value", "Value", "", false, "Card value: T/F, a number, or text (quoted to force a string)"),
            text("comment", "Comment", "", false, "Text after the value"),
            b("delete", "Delete This Keyword", false, "Remove the first card with this keyword instead of setting it"),
        ],
    },
    // TStar HeaderEditorDialog
    // Import: the header cards of another image.
    ParamTable {
        command: "header_import",
        defaults: "-from=",
        params: &[text("from", "Import From", "", false, "Image whose header cards replace the ones of the current image")],
    },
    // TStar CBEDialog controls: the survey combo
    // the two switches of the extraction and the
    // fine alignment of ReferenceAlignDialog
    // which the dialog runs on the downloaded reference
    // before the extraction. The smoothing scale of the dialog has no effect in the reference
    // extractor
    // so it is not offered instead of accepting a value that changes nothing. A
    // reference already on disk stays available for a frame that was aligned by hand.
    ParamTable {
        command: "cbe",
        defaults: "-reference=",
        params: &[
            text("reference", "Reference Image", "", false, "Aligned survey image (FITS or XISF); leave empty to download the survey"),
            i(
                "smoothing",
                "Smoothing Scale",
                16,
                1024,
                128,
                "Gaussian sigma for the large-scale background extraction, in pixels (128 keeps the sigma of the reference)",
            ),
            Param {
                key: "survey",
                label: "HiPS Survey",
                kind: ParamKind::Choice { options: HIPS_SURVEYS, default: "" },
                tooltip: "Survey downloaded and aligned to the frame; a reference image on disk leaves the download alone",
            },
            b("protect_stars", "Protect Stars", false, "Grow the protected zone around bright stars"),
            b("gradient", "Output Gradient Map", false, "Replace the image with the gradient map, not the corrected image"),
            b("flip_h", "Flip Horizontally", false, "Mirror the reference before the extraction, as the alignment dialog does"),
            b("flip_v", "Flip Vertically", false, "Mirror the reference the other way before the extraction"),
            f("rotate", "Rotation", -180.0, 180.0, 0.0, 1.0, 1, "Rotate the reference about its centre before the extraction, in degrees"),
        ],
    },
    // TStar HiPSClient: the combo of the CBE dialog becomes a command of its own
    // so the survey
    // cutout of a solved frame can be downloaded
    // aligned and kept for other tools.
    ParamTable { command: "hips_clear_cache", defaults: "", params: &[] },
    ParamTable {
        command: "hips_fetch",
        defaults: "-hips=CDS/P/DSS2/red -out=",
        params: &[
            Param {
                key: "hips",
                label: "HiPS Survey",
                kind: ParamKind::Choice { options: HIPS_ONLY, default: "CDS/P/DSS2/red" },
                tooltip: "Survey downloaded and aligned to the frame",
            },
            text("out", "Reference File", "", false, "Where the aligned cutout is written"),
        ],
    },
    // the engine `batch_renamer.py`: the template
    // the file selection and the two switches that
    // shape the final name. The counters
    // the tokens and the filters are all part of the
    // template text
    // as in the dialog.
    ParamTable {
        command: "batch_rename",
        defaults: "-pattern={#03}.{ext}",
        params: &[
            text("pattern", "Template", "{#03}.{ext}", false, "e.g. LIGHT_{FILTER}_{EXPOSURE:.0f}s_{DATE-OBS:%Y%m%d}_{#03}.{ext}"),
            text("folder", "Source Folder", "", false, "Folder to scan; the working directory when empty"),
            text("mask", "File Mask", "*", false, "Wildcard on the file name"),
            text("dest", "Destination Folder", "", false, "Leave empty to rename in place"),
            i("start", "Index Start", 0, 999999, 1, "Value of {#} for the first file"),
            b("lower", "Lowercase", false, "Lower-case the whole name"),
            b("slug", "Spaces to Underscore", false, "Replace spaces and drop unsupported characters"),
            b("keep_ext", "Append Extension", true, "Append .{ext} when the template has no {ext}"),
            b("apply", "Apply", false, "Off previews the rename; on renames the files"),
        ],
    },
    // The batch FITS header dialog: `BatchFITSHeaderDialog`: one keyword at a time
    // on the first HDU
    // or on every one
    // added when missing or only replaced.
    ParamTable {
        command: "header_batch",
        defaults: "-key=OBJECT",
        params: &[
            text("key", "Keyword", "", false, "FITS keyword, upper-cased"),
            text("value", "Value", "", false, "T/F, hexadecimal or decimal integer, real, quoted string, or text"),
            text("comment", "Comment", "", false, "Comment of the card (kept when empty on an update)"),
            b("delete", "Delete", false, "Delete the card instead of setting it"),
            b("all_hdus", "All HDUs", false, "Apply to every HDU, not only the first"),
            b("add_if_missing", "Add If Missing", true, "Add the card when the file does not have it"),
            text("folder", "Folder", "", false, "Folder to scan; the working directory when empty"),
            text("mask", "File Mask", "*", false, "Wildcard on the file name"),
        ],
    },
    // the engine `copyastro.py`: the source image (the dialog picks one of the open documents) and
    // the switch that drops the SIP polynomial.
    ParamTable {
        command: "copy_astrometry",
        defaults: "-from=",
        params: &[
            text("from", "Copy From", "", false, "Image that carries the astrometric solution"),
            b("nosip", "Ignore SIP Terms", false, "Copy only the TAN solution, dropping the SIP polynomial"),
        ],
    },
    // TStar CorrectionBrushDialog controls.
    ParamTable {
        command: "correction_brush",
        defaults: "-x=0 -y=0",
        params: &[
            i("x", "X", 0, 100000, 0, "Horizontal position of the brush centre."),
            i("y", "Y", 0, 100000, 0, "Vertical position of the brush centre."),
            i("radius", "Radius", 1, 200, 12, "Brush radius in pixels."),
            f("feather", "Feather", 0.0, 1.0, 0.5, 0.01, 2, "Softness of the brush edge."),
            f("opacity", "Opacity", 0.0, 1.0, 1.0, 0.01, 2, "Strength of the correction."),
            Param {
                key: "channels",
                label: "Channels",
                kind: ParamKind::Choice {
                    options: &[
                        ("rgb", "RGB"),
                        ("r", "Red"),
                        ("g", "Green"),
                        ("b", "Blue"),
                        ("rg", "Red and Green"),
                        ("rb", "Red and Blue"),
                        ("gb", "Green and Blue"),
                    ],
                    default: "rgb",
                },
                tooltip: "Channels the brush corrects.",
            },
            Param {
                key: "method",
                label: "Method",
                kind: ParamKind::Choice {
                    options: &[("ContentAware", "Content-Aware (Slow, Best)"), ("Standard", "Standard (Median)")],
                    default: "ContentAware",
                },
                tooltip: "Fill algorithm.",
            },
        ],
    },
    // TStar Create Mask dialog.
    ParamTable {
        command: "create_mask",
        defaults: "",
        params: &[
            f("lo", "Low", 0.0, 1.0, 0.0, 0.01, 3, "Below it nothing is held."),
            f("hi", "High", 0.0, 1.0, 1.0, 0.01, 3, "Above it nothing is held."),
            f("smooth", "Feather", 0.0, 0.5, 0.05, 0.01, 3, "Width of the fade at the edges of the band."),
            Param {
                key: "soft",
                label: "Soft edges",
                kind: ParamKind::Bool { default: false },
                tooltip: "Two smooth shoulders instead of a band with hard edges.",
            },
            Param {
                key: "invert",
                label: "Invert",
                kind: ParamKind::Bool { default: false },
                tooltip: "Hold everything outside the band instead of inside.",
            },
        ],
    },
    // TStar Apply Mask dialog.
    ParamTable {
        command: "apply_mask",
        defaults: "",
        params: &[Param {
            key: "invert",
            label: "Invert",
            kind: ParamKind::Bool { default: false },
            tooltip: "Read the mask the other way round.",
        }],
    },
    // the engine Narrowband Integration dialog.
    ParamTable {
        command: "nb_integration",
        defaults: "-ha= -sii= -oiii=",
        params: &[
            Param {
                key: "ha",
                label: "Ha frame",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Monochrome frame of hydrogen, 656 nm (hue 4 degrees).",
            },
            Param {
                key: "sii",
                label: "SII frame",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Monochrome frame of sulphur, 672 nm (hue 0 degrees).",
            },
            Param {
                key: "oiii",
                label: "OIII frame",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Monochrome frame of oxygen, 496 nm (hue 156 degrees).",
            },
            Param {
                key: "ha_hue",
                label: "Ha hue",
                kind: ParamKind::Float { min: 0.0, max: 360.0, default: 4.0, step: 1.0, decimals: 1 },
                tooltip: "Hue of the Ha layer in degrees.",
            },
            Param {
                key: "sii_hue",
                label: "SII hue",
                kind: ParamKind::Float { min: 0.0, max: 360.0, default: 0.0, step: 1.0, decimals: 1 },
                tooltip: "Hue of the SII layer in degrees.",
            },
            Param {
                key: "oiii_hue",
                label: "OIII hue",
                kind: ParamKind::Float { min: 0.0, max: 360.0, default: 156.0, step: 1.0, decimals: 1 },
                tooltip: "Hue of the OIII layer in degrees.",
            },
            Param {
                key: "ha_amount",
                label: "Ha amount",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 1.0, step: 0.05, decimals: 2 },
                tooltip: "Weight of the Ha layer before the screen blend.",
            },
            Param {
                key: "sii_amount",
                label: "SII amount",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 1.0, step: 0.05, decimals: 2 },
                tooltip: "Weight of the SII layer before the screen blend.",
            },
            Param {
                key: "oiii_amount",
                label: "OIII amount",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 1.0, step: 0.05, decimals: 2 },
                tooltip: "Weight of the OIII layer before the screen blend.",
            },
            Param {
                key: "ha_sat",
                label: "Ha saturation",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 1.0, step: 0.05, decimals: 2 },
                tooltip: "One keeps the hue of the layer, zero its grey.",
            },
            Param {
                key: "sii_sat",
                label: "SII saturation",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 1.0, step: 0.05, decimals: 2 },
                tooltip: "One keeps the hue of the layer, zero its grey.",
            },
            Param {
                key: "oiii_sat",
                label: "OIII saturation",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 1.0, step: 0.05, decimals: 2 },
                tooltip: "One keeps the hue of the layer, zero its grey.",
            },
            Param {
                key: "ha_levels",
                label: "Ha levels",
                kind: ParamKind::Text { default: "0,0.5,1", multiline: false },
                tooltip: "Black, mid and white of the Ha layer.",
            },
            Param {
                key: "sii_levels",
                label: "SII levels",
                kind: ParamKind::Text { default: "0,0.5,1", multiline: false },
                tooltip: "Black, mid and white of the SII layer.",
            },
            Param {
                key: "oiii_levels",
                label: "OIII levels",
                kind: ParamKind::Text { default: "0,0.5,1", multiline: false },
                tooltip: "Black, mid and white of the OIII layer.",
            },
        ],
    },
    // the engine Isophote Modeler dialog.
    ParamTable {
        command: "isophote",
        defaults: "-sma0=10 -eps=0.2 -step=0.1 -sclip=3",
        params: &[
            Param {
                key: "cx",
                label: "Centre x",
                kind: ParamKind::Float { min: 0.0, max: 100000.0, default: 0.0, step: 1.0, decimals: 1 },
                tooltip: "Column of the centre of the galaxy, zero for the middle of the frame.",
            },
            Param {
                key: "cy",
                label: "Centre y",
                kind: ParamKind::Float { min: 0.0, max: 100000.0, default: 0.0, step: 1.0, decimals: 1 },
                tooltip: "Row of the centre of the galaxy, zero for the middle of the frame.",
            },
            Param {
                key: "sma0",
                label: "Start semimajor axis",
                kind: ParamKind::Float { min: 1.0, max: 100000.0, default: 10.0, step: 1.0, decimals: 1 },
                tooltip: "Semimajor axis where the fit starts, in pixels.",
            },
            Param {
                key: "eps",
                label: "Start ellipticity",
                kind: ParamKind::Float { min: 0.0, max: 0.95, default: 0.2, step: 0.01, decimals: 2 },
                tooltip: "Ellipticity the fit starts from.",
            },
            Param {
                key: "pa",
                label: "Start angle (deg)",
                kind: ParamKind::Float { min: 0.0, max: 180.0, default: 0.0, step: 1.0, decimals: 1 },
                tooltip: "Position angle of the semimajor axis in degrees.",
            },
            Param {
                key: "minsma",
                label: "Smallest semimajor axis",
                kind: ParamKind::Float { min: 0.0, max: 100000.0, default: 0.0, step: 1.0, decimals: 1 },
                tooltip: "Innermost semimajor axis, zero for the centre.",
            },
            Param {
                key: "maxsma",
                label: "Largest semimajor axis",
                kind: ParamKind::Float { min: 0.0, max: 100000.0, default: 0.0, step: 1.0, decimals: 1 },
                tooltip: "Outermost semimajor axis, zero for the edge of the frame.",
            },
            Param {
                key: "step",
                label: "Step",
                kind: ParamKind::Float { min: 0.01, max: 0.9, default: 0.1, step: 0.01, decimals: 2 },
                tooltip: "Relative growth of the semimajor axis between two isophotes.",
            },
            Param {
                key: "sclip",
                label: "Sigma clip",
                kind: ParamKind::Float { min: 0.5, max: 20.0, default: 3.0, step: 0.5, decimals: 1 },
                tooltip: "Sigma of the clipping of the samples.",
            },
            Param {
                key: "nclip",
                label: "Clip iterations",
                kind: ParamKind::Int { min: 0, max: 20, default: 0 },
                tooltip: "How many times the samples are clipped.",
            },
            Param {
                key: "downsample",
                label: "Downsample",
                kind: ParamKind::Int { min: 1, max: 16, default: 1 },
                tooltip: "Fit on a binned copy of the frame.",
            },
            Param {
                key: "wedge",
                label: "Mask wedge",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Angle and width in degrees of a wedge to mask, empty for none.",
            },
            Param {
                key: "fix_center",
                label: "Fix centre",
                kind: ParamKind::Bool { default: false },
                tooltip: "Hold the centre of the ellipses.",
            },
            Param {
                key: "fix_pa",
                label: "Fix angle",
                kind: ParamKind::Bool { default: false },
                tooltip: "Hold the position angle of the ellipses.",
            },
            Param {
                key: "fix_eps",
                label: "Fix ellipticity",
                kind: ParamKind::Bool { default: false },
                tooltip: "Hold the ellipticity of the ellipses.",
            },
            Param {
                key: "high_harm",
                label: "Upper harmonics",
                kind: ParamKind::Bool { default: false },
                tooltip: "Add the third and fourth harmonics to the model.",
            },
            Param {
                key: "model",
                label: "Model file",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the model image is written, empty for nowhere.",
            },
            Param {
                key: "residual",
                label: "Residual file",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the residual image is written, empty for nowhere.",
            },
            Param {
                key: "table",
                label: "Table file",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the table of the isophotes is written, empty for nowhere.",
            },
        ],
    },
    // the engine Banding Blaster.
    ParamTable {
        command: "banding_reduction",
        defaults: "",
        params: &[
            Param {
                key: "amount",
                label: "Amount",
                kind: ParamKind::Float { min: 0.0, max: 4.0, default: 1.0, step: 0.05, decimals: 2 },
                tooltip: "How much of the measured row offset is removed.",
            },
            Param {
                key: "protect",
                label: "Protect highlights",
                kind: ParamKind::Bool { default: true },
                tooltip: "Keep the bright pixels out of the row medians.",
            },
            Param {
                key: "sigma",
                label: "Protection sigma",
                kind: ParamKind::Float { min: 0.0, max: 20.0, default: 3.0, step: 0.5, decimals: 1 },
                tooltip: "How many robust sigmas above the median a pixel may lie before it is excluded.",
            },
            Param {
                key: "axis",
                label: "Direction",
                kind: ParamKind::Choice { options: &[("h", "Rows"), ("v", "Columns")], default: "h" },
                tooltip: "Correct the rows, which removes horizontal bands, or the columns.",
            },
            Param {
                key: "channels",
                label: "Channels",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Channels to correct, one based and comma separated; empty for all of them.",
            },
        ],
    },
    // the engine Linear Blaster.
    ParamTable {
        command: "linear_defect",
        defaults: "-p0=0,0 -p1=10,10",
        params: &[
            Param {
                key: "p0",
                label: "First end",
                kind: ParamKind::Text { default: "0,0", multiline: false },
                tooltip: "Column and row of the first end of the defect.",
            },
            Param {
                key: "p1",
                label: "Second end",
                kind: ParamKind::Text { default: "10,10", multiline: false },
                tooltip: "Column and row of the second end of the defect.",
            },
            Param {
                key: "mid",
                label: "Handle",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Column and row of the handle of a bent defect, empty for a straight one.",
            },
            Param {
                key: "thickness",
                label: "Thickness",
                kind: ParamKind::Float { min: 1.0, max: 200.0, default: 6.0, step: 1.0, decimals: 1 },
                tooltip: "Width of the band that is healed.",
            },
            Param {
                key: "feather",
                label: "Feather",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 0.5, step: 0.05, decimals: 2 },
                tooltip: "Softness of the rim of the band.",
            },
            Param {
                key: "opacity",
                label: "Opacity",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 1.0, step: 0.05, decimals: 2 },
                tooltip: "How much of the heal is applied.",
            },
            Param {
                key: "full",
                label: "Extend to the border",
                kind: ParamKind::Bool { default: false },
                tooltip: "Carry the band along the ends to the edge of the frame.",
            },
            Param {
                key: "channels",
                label: "Channels",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Channels to heal, one based and comma separated; empty for all of them.",
            },
        ],
    },
    // the engine Image Peeker astrometric distortion pane: the mesh of the grid
    // the amplification of
    // the arrows (0..200)
    // the pixel size in microns and the bins of the histogram.
    ParamTable {
        command: "astrometric_distortion",
        defaults: "",
        params: &[
            i("grid", "Grid", 2, 200, 10, "Sample points on each side of the mesh drawn over the frame."),
            f("amplify", "Amplify", 0.0, 200.0, 20.0, 1.0, 1, "How much the arrows of the grid are stretched."),
            f("pixel", "Pixel size", 0.1, 30.0, 3.76, 0.01, 2, "Pixel size of the camera, in microns."),
            f("scale", "Arcsec/pixel", 0.01, 20.0, 1.0, 0.01, 3, "Plate scale that turns the pixel residuals into arc seconds."),
            i("bins", "Bins", 1, 512, 30, "Bars of the residual histogram."),
            f("threshold", "Threshold", 1.0, 100.0, 5.0, 0.5, 1, "Detection threshold of the stars, in background sigmas."),
        ],
    },
    // the engine Continuum Subtraction (`ContinuumProcessingThread`): the continuum frame
    // Q

    // the engine SLaP toolkit: the colourise palette of the window
    // one of its five canned recipes
    // and one of its five guidance cards. The recipes and the palettes are listed by the command.
    ParamTable {
        command: "slap",
        defaults: "'-palette=White Light Solar (warm yellow)'",
        params: &[
            Param {
                key: "palette",
                label: "Colourise",
                kind: ParamKind::Choice { options: SLAP_PALETTES, default: "White Light Solar (warm yellow)" },
                tooltip: "Palette applied to the frame by the colourise step.",
            },
            Param {
                key: "workflow",
                label: "Recipe",
                kind: ParamKind::Choice { options: SLAP_RECIPES, default: "SLaP - Solar Surface" },
                tooltip: "Canned workflow of the toolkit, with the note of every step.",
            },
            Param {
                key: "tips",
                label: "Guidance",
                kind: ParamKind::Choice { options: SLAP_MODES, default: "Solar - Surface" },
                tooltip: "Recommended settings of every tool for this kind of data.",
            },
        ],
    },
    // the engine Signature Insert: a raster with alpha
    // one of the nine anchors of the dialog
    // the
    // margin from the border
    // scale and rotation of the insert and the opacity of the blend.
    ParamTable {
        command: "signature_insert",
        defaults: "-image=signature.png",
        params: &[
            Param {
                key: "image",
                label: "Signature",
                kind: ParamKind::Text { default: "signature.png", multiline: false },
                tooltip: "PNG with an alpha channel to blend over the frame.",
            },
            Param {
                key: "anchor",
                label: "Position",
                kind: ParamKind::Choice { options: SIGNATURE_ANCHORS, default: "bottom_right" },
                tooltip: "Anchor point the signature is placed on.",
            },
            Param {
                key: "margin",
                label: "Margin",
                kind: ParamKind::Text { default: "20,20", multiline: false },
                tooltip: "Distance from the border, in pixels: column,row.",
            },
            f("scale", "Scale", 1.0, 1000.0, 100.0, 1.0, 0, "Size of the signature in per cent."),
            f("rotation", "Rotation", -360.0, 360.0, 0.0, 1.0, 1, "Clockwise rotation in degrees."),
            f("opacity", "Opacity", 0.0, 100.0, 100.0, 1.0, 0, "How much of the signature is mixed in."),
        ],
    },
    // the engine Blemish Blaster spot heal (`_BlemishWorker`): centre
    // radius 1..900 (default 12)

    // feather 0..1 (slider 0..100 percent, default 50)
    // opacity 0..1 (default 100 percent).
    ParamTable {
        command: "spot_heal",
        defaults: "-x=0 -y=0",
        params: &[
            i("x", "Column", 0, 200000, 0, "Column of the centre of the blemish."),
            i("y", "Row", 0, 200000, 0, "Row of the centre of the blemish."),
            i("radius", "Radius", 1, 900, 12, "Radius of the healed disc, in pixels."),
            f("feather", "Feather", 0.0, 1.0, 0.5, 0.05, 2, "Width of the soft edge, as a fraction of the radius."),
            f("opacity", "Opacity", 0.0, 1.0, 1.0, 0.05, 2, "How much of the healed disc is mixed in."),
            Param {
                key: "channels",
                label: "Channels",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Channels to heal, one based and comma separated; empty for all of them.",
            },
            // The clone stamp of the same window: filled, the tool copies a dab from the sample
            // point onto the target instead of healing a spot.
            text("target", "Target:", "", false, "Clone stamp: the x,y the dab is laid on"),
            text("source", "Sample:", "", false, "Clone stamp: the x,y the dab is copied from"),
        ],
    },
    // the engine sensor tilt analysis.
    ParamTable {
        command: "tilt_analysis",
        defaults: "-pixel=3.76 -focal=750 -aperture=150",
        params: &[
            Param {
                key: "pixel",
                label: "Pixel size (um)",
                kind: ParamKind::Float { min: 0.5, max: 30.0, default: 3.76, step: 0.01, decimals: 2 },
                tooltip: "Size of a pixel of the sensor in microns.",
            },
            Param {
                key: "focal",
                label: "Focal length (mm)",
                kind: ParamKind::Float { min: 10.0, max: 10000.0, default: 750.0, step: 1.0, decimals: 1 },
                tooltip: "Focal length of the telescope in millimetres.",
            },
            Param {
                key: "aperture",
                label: "Aperture (mm)",
                kind: ParamKind::Float { min: 5.0, max: 5000.0, default: 150.0, step: 1.0, decimals: 1 },
                tooltip: "Clear aperture of the telescope in millimetres.",
            },
            Param {
                key: "sigma",
                label: "Sigma clip",
                kind: ParamKind::Float { min: 0.5, max: 10.0, default: 2.5, step: 0.1, decimals: 1 },
                tooltip: "Sigma of the clipping of the star widths.",
            },
            Param {
                key: "stars",
                label: "Most stars",
                kind: ParamKind::Int { min: 15, max: 100000, default: 1000 },
                tooltip: "How many of the detected stars the fit uses.",
            },
            Param {
                key: "catalog",
                label: "Star catalogue",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "A file of x,y,a,b lines to fit instead of the stars of the frame, empty for the frame.",
            },
            Param {
                key: "plane",
                label: "Plane file",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the defocus plane is written, empty for nowhere.",
            },
            Param {
                key: "save",
                label: "Replace the frame",
                kind: ParamKind::Bool { default: false },
                tooltip: "Put the defocus plane in the frame instead of only reporting the fit.",
            },
        ],
    },
    // the engine Unwarp (SIP removal).
    ParamTable {
        command: "unwarp",
        defaults: "-order=3",
        params: &[
            Param {
                key: "order",
                label: "Interpolation",
                kind: ParamKind::IntChoice { options: &[(0, "Nearest"), (1, "Bilinear"), (3, "Bicubic")], default: 3 },
                tooltip: "How the source is read between its samples.",
            },
            Param {
                key: "fill",
                label: "Outside value",
                kind: ParamKind::Float { min: -1.0, max: 1.0, default: 0.0, step: 0.01, decimals: 3 },
                tooltip: "What the samples outside the source footprint become.",
            },
        ],
    },
    // the engine planetary derotation.
    ParamTable {
        command: "derotate",
        defaults: "-cx=0 -cy=0 -r=1 -dlon=0 -pole=0 -sublat=0",
        params: &[
            Param {
                key: "cx",
                label: "Centre x (px)",
                kind: ParamKind::Float { min: 0.0, max: 100000.0, default: 0.0, step: 1.0, decimals: 2 },
                tooltip: "Centre of the disc across the frame.",
            },
            Param {
                key: "cy",
                label: "Centre y (px)",
                kind: ParamKind::Float { min: 0.0, max: 100000.0, default: 0.0, step: 1.0, decimals: 2 },
                tooltip: "Centre of the disc down the frame.",
            },
            Param {
                key: "r",
                label: "Radius (px)",
                kind: ParamKind::Float { min: 1.0, max: 100000.0, default: 100.0, step: 1.0, decimals: 2 },
                tooltip: "Radius of the disc in pixels.",
            },
            Param {
                key: "dlon",
                label: "Rotation (deg)",
                kind: ParamKind::Float { min: -180.0, max: 180.0, default: 0.0, step: 0.1, decimals: 2 },
                tooltip: "How far the body turned between the two frames, positive westwards.",
            },
            Param {
                key: "pole",
                label: "Pole angle (deg)",
                kind: ParamKind::Float { min: -180.0, max: 180.0, default: 0.0, step: 0.1, decimals: 2 },
                tooltip: "Position angle of the spin axis in the image.",
            },
            Param {
                key: "sublat",
                label: "Sub-observer latitude (deg)",
                kind: ParamKind::Float { min: -90.0, max: 90.0, default: 0.0, step: 0.1, decimals: 2 },
                tooltip: "How far the pole leans towards the viewer, positive when the north pole does.",
            },
            Param {
                key: "border",
                label: "Outside value",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 0.0, step: 0.01, decimals: 2 },
                tooltip: "What the pixels off the disc, and the points that turned away, become.",
            },
        ],
    },
    // the engine Perfect Palette Picker.
    ParamTable {
        command: "palette_pick",
        defaults: "-name=SHO",
        params: &[
            Param {
                key: "name",
                label: "Palette",
                kind: ParamKind::Choice {
                    options: &[
                        ("SHO", "SHO"),
                        ("HOO", "HOO"),
                        ("HOS", "HOS"),
                        ("HSO", "HSO"),
                        ("HSS", "HSS"),
                        ("OHH", "OHH"),
                        ("OHS", "OHS"),
                        ("OOS", "OOS"),
                        ("OSH", "OSH"),
                        ("OSS", "OSS"),
                        ("SHH", "SHH"),
                        ("SOH", "SOH"),
                        ("SOO", "SOO"),
                        ("HHO", "HHO"),
                        ("Realistic1", "Realistic 1"),
                        ("Realistic2", "Realistic 2"),
                        ("Foraxx", "Foraxx"),
                        ("Dynamic Inverse", "Dynamic Inverse"),
                    ],
                    default: "SHO",
                },
                tooltip: "One of the eighteen palettes of the gallery.",
            },
            Param {
                key: "ha",
                label: "Ha frame",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Hydrogen alpha frame, any two of Ha, OIII and SII are enough.",
            },
            Param {
                key: "oiii",
                label: "OIII frame",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Oxygen three frame.",
            },
            Param {
                key: "sii",
                label: "SII frame",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Sulphur two frame.",
            },
            Param {
                key: "osc1",
                label: "Colour frame 1",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "A colour frame of a one shot colour camera: red is hydrogen, green and blue oxygen.",
            },
            Param {
                key: "osc2",
                label: "Colour frame 2",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "A second colour frame: red is sulphur, green and blue oxygen.",
            },
            Param {
                key: "out",
                label: "Output file",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the palette is written, empty to replace the frame of the viewer.",
            },
        ],
    },
    // the engine Astro Catalogue Viewer exporter.
    ParamTable {
        command: "catalogue_export",
        defaults: "-format=fit",
        params: &[
            Param {
                key: "name",
                label: "Image name",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "The catalogue name of the frame, M31, NGC 5060 and so on, it picks the folder.",
            },
            Param {
                key: "format",
                label: "Format",
                kind: ParamKind::Choice { options: &[("fit", "FIT"), ("tif", "TIFF"), ("png", "PNG"), ("jpg", "JPG")], default: "fit" },
                tooltip: "Container of the written file.",
            },
            Param {
                key: "master",
                label: "Master folder",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Folder of the frames outside the four catalogues, required.",
            },
            Param {
                key: "messier",
                label: "Messier folder",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the M frames go, empty for the master folder.",
            },
            Param {
                key: "ngc",
                label: "NGC folder",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the NGC frames go, empty for the master folder.",
            },
            Param {
                key: "ic",
                label: "IC folder",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the IC frames go, empty for the master folder.",
            },
            Param {
                key: "caldwell",
                label: "Caldwell folder",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Where the C frames go, empty for the master folder.",
            },
        ],
    },
    // the engine Image Peeker focal plane surfaces.
    ParamTable {
        command: "focal_plane",
        defaults: "-pixel=3.76 -deg=3 -coarse=128",
        params: &[
            Param {
                key: "pixel",
                label: "Pixel size (um)",
                kind: ParamKind::Float { min: 0.5, max: 30.0, default: 3.76, step: 0.01, decimals: 2 },
                tooltip: "Size of a pixel of the sensor, it turns the star widths into microns.",
            },
            Param {
                key: "deg",
                label: "Polynomial degree",
                kind: ParamKind::Int { min: 1, max: 6, default: 3 },
                tooltip: "Highest degree of the surfaces, lowered when the stars are too few.",
            },
            Param {
                key: "coarse",
                label: "Fit grid",
                kind: ParamKind::Int { min: 8, max: 512, default: 128 },
                tooltip: "Samples per side of the coarse grid the fit runs on.",
            },
            Param {
                key: "catalog",
                label: "Star catalogue",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "A file of x,y,a,b,theta lines with the star shapes, as the Peeker measures them.",
            },
            Param {
                key: "prefix",
                label: "Output prefix",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Base name of the three written surfaces, empty to only report the ranges.",
            },
        ],
    },
    ParamTable {
        command: "field_curvature",
        defaults: "-pixel=3.76 -deg=4",
        params: &[
            Param {
                key: "pixel",
                label: "Pixel size (um)",
                kind: ParamKind::Float { min: 0.5, max: 30.0, default: 3.76, step: 0.01, decimals: 2 },
                tooltip: "Size of a pixel of the sensor, it turns the star widths into microns.",
            },
            Param {
                key: "deg",
                label: "Cells per side",
                kind: ParamKind::Int { min: 2, max: 32, default: 4 },
                tooltip: "How many cells the frame is cut into, the mosaic takes the median of each.",
            },
            Param {
                key: "catalog",
                label: "Star catalogue",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "A file of x,y,a,b lines with the star shapes, comma separated.",
            },
            Param {
                key: "prefix",
                label: "Output file",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "Name of the written mosaic, empty to only report the star count.",
            },
        ],
    },
    // the engine Diffraction Spikes dialog.
    ParamTable {
        command: "star_spikes",
        defaults: "-bscale=10,30 -shrink=1,5",
        params: &[
            Param {
                key: "radius",
                label: "Pupil radius",
                kind: ParamKind::Float { min: 1.0, max: 512.0, default: 128.0, step: 1.0, decimals: 1 },
                tooltip: "Radius of the telescope pupil in pixels of the simulation.",
            },
            Param {
                key: "obstruction",
                label: "Obstruction",
                kind: ParamKind::Float { min: 0.0, max: 0.99, default: 0.2, step: 0.01, decimals: 2 },
                tooltip: "Central obstruction as a share of the pupil radius.",
            },
            Param {
                key: "vanes",
                label: "Number of vanes",
                kind: ParamKind::Int { min: 2, max: 8, default: 4 },
                tooltip: "Spider vanes of the telescope, from two to eight.",
            },
            Param {
                key: "vane_width",
                label: "Vane width",
                kind: ParamKind::Float { min: 0.0, max: 50.0, default: 4.0, step: 0.5, decimals: 2 },
                tooltip: "Thickness of a vane in pixels of the simulation.",
            },
            Param {
                key: "rotation",
                label: "Rotation (deg)",
                kind: ParamKind::Float { min: 0.0, max: 360.0, default: 0.0, step: 1.0, decimals: 1 },
                tooltip: "Rotation of the vanes in degrees.",
            },
            Param {
                key: "flux_min",
                label: "Flux min",
                kind: ParamKind::Float { min: 0.0, max: 999999.0, default: 30.0, step: 10.0, decimals: 1 },
                tooltip: "Faintest star that receives spikes.",
            },
            Param {
                key: "flux_max",
                label: "Flux max",
                kind: ParamKind::Float { min: 0.0, max: 999999.0, default: 300.0, step: 10.0, decimals: 1 },
                tooltip: "Flux at which a star gets the smallest shrink and the largest gain.",
            },
            Param {
                key: "bscale_min",
                label: "Smallest gain",
                kind: ParamKind::Float { min: 1.0, max: 200.0, default: 10.0, step: 1.0, decimals: 1 },
                tooltip: "Gain of the spikes of the faintest star.",
            },
            Param {
                key: "bscale_max",
                label: "Largest gain",
                kind: ParamKind::Float { min: 1.0, max: 200.0, default: 30.0, step: 1.0, decimals: 1 },
                tooltip: "Gain of the spikes of the brightest star.",
            },
            Param {
                key: "shrink_min",
                label: "Smallest shrink",
                kind: ParamKind::Float { min: 0.1, max: 20.0, default: 1.0, step: 0.1, decimals: 2 },
                tooltip: "Shrink of the pattern for the brightest stars.",
            },
            Param {
                key: "shrink_max",
                label: "Largest shrink",
                kind: ParamKind::Float { min: 0.1, max: 20.0, default: 5.0, step: 0.1, decimals: 2 },
                tooltip: "Shrink of the pattern for the faintest stars.",
            },
            Param {
                key: "boost",
                label: "Spike boost",
                kind: ParamKind::Float { min: 0.1, max: 10.0, default: 1.5, step: 0.1, decimals: 2 },
                tooltip: "Multiplier of the whole pattern.",
            },
            Param {
                key: "blur",
                label: "PSF blur sigma",
                kind: ParamKind::Float { min: 0.1, max: 10.0, default: 2.0, step: 0.1, decimals: 2 },
                tooltip: "Blur applied to the simulated point spread function.",
            },
            Param {
                key: "threshold",
                label: "Detection threshold",
                kind: ParamKind::Float { min: 0.5, max: 50.0, default: 5.0, step: 0.5, decimals: 2 },
                tooltip: "Sigma threshold of the star detection.",
            },
        ],
    },
    // the engine WebP export.
    ParamTable {
        command: "save_webp",
        defaults: "picture.webp",
        params: &[
            Param {
                key: "file",
                label: "File",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "The WebP file to write.",
            },
            Param {
                key: "quality",
                label: "Quality",
                kind: ParamKind::Float { min: 0.0, max: 100.0, default: 90.0, step: 1.0, decimals: 0 },
                tooltip: "Quality of the lossy encoder, from 0 to 100.",
            },
            Param {
                key: "lossless",
                label: "Lossless",
                kind: ParamKind::Bool { default: false },
                tooltip: "Write a lossless picture instead of a lossy one.",
            },
        ],
    },
    // the engine Dither Analysis: the alignment file of the sequence.
    ParamTable {
        command: "dither_analysis",
        defaults: "alignment.sasd",
        params: &[Param {
            key: "file",
            label: "Alignment file",
            kind: ParamKind::Text { default: "", multiline: false },
            tooltip: "The .sasd file written by the registration.",
        }],
    },
    // the engine Magnitude Tool: a frame and its catalogue
    // measured.
    ParamTable {
        command: "magnitude_measure",
        defaults: "-band=L -sigma=5 -clip=2.5 -sys=0.10 -cat=stars.csv -region= -bg=",
        params: &[
            Param {
                key: "band",
                label: "Band",
                kind: ParamKind::Choice { options: BANDS, default: "L" },
                tooltip: "The band of the frame, which picks the catalogue magnitude: L and G read V, R reads R, B reads B.",
            },
            Param {
                key: "sigma",
                label: "Detection sigma",
                kind: ParamKind::Float { min: 0.5, max: 50.0, default: 5.0, step: 0.5, decimals: 2 },
                tooltip: "Threshold of the star detection, in multiples of the background noise.",
            },
            Param {
                key: "clip",
                label: "Zero point clip",
                kind: ParamKind::Float { min: 1.0, max: 10.0, default: 2.5, step: 0.5, decimals: 2 },
                tooltip: "Outlier rejection of the zero point, in standard deviations over three passes.",
            },
            Param {
                key: "sys",
                label: "Systematic floor (mag)",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 0.10, step: 0.01, decimals: 2 },
                tooltip: "Calibration uncertainty added in quadrature to the statistical error.",
            },
            Param {
                key: "cat",
                label: "Catalogue file",
                kind: ParamKind::Text { default: "stars.csv", multiline: false },
                tooltip: "CSV of x, y, mag, a, b in pixels or ra, dec, mag in degrees when the image has a WCS.",
            },
            Param {
                key: "region",
                label: "Object region",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "x, y, width, height of the object to measure, empty to skip it.",
            },
            Param {
                key: "bg",
                label: "Background region",
                kind: ParamKind::Text { default: "", multiline: false },
                tooltip: "x, y, width, height of the sky sample, empty for the whole frame.",
            },
        ],
    },
    // the engine PSF kernel of the convo/deconvo tool.
    ParamTable {
        command: "psf_kernel",
        defaults: "-radius=3 -kurtosis=2 -aspect=1 -rotation=0 psf.fit",
        params: &[
            Param {
                key: "radius",
                label: "PSF radius",
                kind: ParamKind::Float { min: 0.1, max: 100.0, default: 3.0, step: 0.1, decimals: 2 },
                tooltip: "Sigma of the kernel along its long axis, in pixels.",
            },
            Param {
                key: "kurtosis",
                label: "PSF shape",
                kind: ParamKind::Float { min: 0.1, max: 10.0, default: 2.0, step: 0.1, decimals: 2 },
                tooltip: "Exponent of the Gaussian: below one the wings are heavier, above one they fall faster.",
            },
            Param {
                key: "aspect",
                label: "PSF aspect ratio",
                kind: ParamKind::Float { min: 0.1, max: 10.0, default: 1.0, step: 0.1, decimals: 2 },
                tooltip: "Ratio between the two axes of the kernel; one is round.",
            },
            Param {
                key: "rotation",
                label: "PSF rotation (deg)",
                kind: ParamKind::Float { min: 0.0, max: 360.0, default: 0.0, step: 1.0, decimals: 2 },
                tooltip: "Angle of the long axis.",
            },
            Param {
                key: "out",
                label: "Kernel file",
                kind: ParamKind::Text { default: "psf.fit", multiline: false },
                tooltip: "The FITS file the kernel is written to.",
            },
        ],
    },
    // the engine Larson-Sekanina rotational gradient.
    ParamTable {
        command: "larsen",
        defaults: "-angular=1 -radial=0 -center=0,0",
        params: &[
            Param {
                key: "center",
                label: "Centre",
                kind: ParamKind::Text { default: "0,0", multiline: false },
                tooltip: "x, y of the centre; 0,0 takes the middle of the frame.",
            },
            Param {
                key: "radial",
                label: "Radial step (px)",
                kind: ParamKind::Float { min: 0.0, max: 50.0, default: 0.0, step: 0.1, decimals: 2 },
                tooltip: "Offset of the radius of the rotated copy; zero turns the frame alone.",
            },
            Param {
                key: "angular",
                label: "Angular step (deg)",
                kind: ParamKind::Float { min: 0.1, max: 360.0, default: 1.0, step: 0.1, decimals: 2 },
                tooltip: "Angle of the rotation between the frame and its copy.",
            },
            Param {
                key: "divide",
                label: "Divide instead of subtract",
                kind: ParamKind::Bool { default: false },
                tooltip: "Keep the ratio to the median of the rotation instead of the positive difference.",
            },
        ],
    },
    // the engine Resize Canvas.
    ParamTable {
        command: "resizecanvas",
        defaults: "-width=1000 -height=1000 -anchor=center -fill=0",
        params: &[
            Param {
                key: "width",
                label: "New width (px)",
                kind: ParamKind::Int { min: 1, max: 200000, default: 1000 },
                tooltip: "Width of the new canvas.",
            },
            Param {
                key: "height",
                label: "New height (px)",
                kind: ParamKind::Int { min: 1, max: 200000, default: 1000 },
                tooltip: "Height of the new canvas.",
            },
            Param {
                key: "anchor",
                label: "Pinned to",
                kind: ParamKind::Choice { options: CANVAS_ANCHORS, default: "center" },
                tooltip: "The side that keeps its place: the new canvas grows or crops away from it.",
            },
            Param {
                key: "fill",
                label: "Fill value",
                kind: ParamKind::Float { min: 0.0, max: 1.0, default: 0.0, step: 0.01, decimals: 2 },
                tooltip: "Value of the new pixels the frame does not cover.",
            },
        ],
    },
    // the engine Photoshop large document export.
    ParamTable {
        command: "save_psb",
        defaults: "picture.psb",
        params: &[Param {
            key: "file",
            label: "File",
            kind: ParamKind::Text { default: "", multiline: false },
            tooltip: "The Photoshop large document to write.",
        }],
    },
    // the engine Frequency Separation dialog.
    ParamTable {
        command: "freqsep",
        defaults: "",
        params: &[
            Param {
                key: "method",
                label: "Method",
                kind: ParamKind::Choice {
                    options: &[("gaussian", "Gaussian"), ("median", "Median"), ("bilateral", "Bilateral")],
                    default: "gaussian",
                },
                tooltip: "Gaussian, CPU float32 Median (radius must map to kernel size 1, 3 or 5), or edge-aware Bilateral.",
            },
            f("radius", "Radius", 0.2, 20.0, 10.0, 0.5, 1, "Sigma of the Gaussian or radius used by Median/Bilateral."),
            i("tolerance", "Tolerance", 0, 100, 50, "Bilateral colour sensitivity percentage; ignored by Gaussian and Median."),
            f("sharpen", "Detail", 0.0, 3.0, 1.0, 0.05, 2, "How much of the detail the blur cannot hold is put back."),
        ],
    },
    // the engine FX dialog.
    ParamTable {
        command: "fx",
        defaults: "",
        params: &[
            Param {
                key: "effect",
                label: "Effect",
                kind: ParamKind::Choice {
                    options: &[
                        ("orton_glow", "Orton Glow"),
                        ("soft_focus", "Soft Focus"),
                        ("bloom", "Bloom"),
                        ("vignette", "Vignette"),
                        ("split_tone", "Split Tone"),
                        ("film_grain", "Film Grain"),
                    ],
                    default: "orton_glow",
                },
                tooltip: "The grain is drawn with random numbers.",
            },
            f("opacity", "Opacity", 0.0, 1.0, 0.5, 0.01, 2, "How much of the effect is mixed back in."),
            f("blur_radius", "Blur radius", 1.0, 100.0, 15.0, 0.5, 1, "Sigma of the blur, in pixels."),
            f("glow_brightness", "Glow brightness", 0.5, 3.0, 1.4, 0.01, 2, "How much the blurred duplicate is brightened."),
            f(
                "highlight_protect",
                "Highlight protection",
                0.0,
                1.0,
                0.5,
                0.01,
                2,
                "Holds the effect back where the image is already bright.",
            ),
            f(
                "luma_recovery",
                "Luma recovery",
                0.0,
                1.0,
                0.7,
                0.01,
                2,
                "Pulls a blend that ran away in brightness back to the luminance of the layers.",
            ),
            f("threshold", "Highlight threshold", 0.0, 1.0, 0.7, 0.01, 2, "Only what is brighter than this blooms."),
            f("brightness", "Highlight brightness", 0.5, 4.0, 1.5, 0.01, 2, "How much the isolated highlights are brightened."),
            f("amount", "Amount", 0.0, 1.0, 0.5, 0.01, 2, "How dark the corners become."),
            f("radius", "Radius", 0.1, 2.0, 1.0, 0.01, 2, "Where the darkening begins, one being the shorter half side of the frame."),
            f("softness", "Softness", 0.01, 1.5, 0.4, 0.01, 2, "How gradual the darkening is."),
            f("shadow_hue", "Shadow hue", 0.0, 360.0, 220.0, 1.0, 0, "Hue the shadows are tinted with."),
            f("highlight_hue", "Highlight hue", 0.0, 360.0, 40.0, 1.0, 0, "Hue the highlights are tinted with."),
            f("balance", "Balance", -1.0, 1.0, 0.0, 0.01, 2, "Shifts the point where the shadows end and the highlights begin."),
            f("strength", "Strength", 0.0, 1.0, 0.3, 0.01, 2, "How much of the tint is mixed in."),
            Param {
                key: "blend_mode",
                label: "Blend mode",
                kind: ParamKind::Choice {
                    options: &[("screen", "Screen"), ("soft_light", "Soft Light"), ("lighten", "Lighten")],
                    default: "screen",
                },
                tooltip: "How the blurred duplicate is put back over the image.",
            },
        ],
    },
    // TStar PlateSolvingDialog: the hint of the centre of the field
    // the radius it is searched
    // within and the pixel scale
    // which the dialog works out from the focal length of the optics
    // and the pixel size of the sensor.
    ParamTable {
        command: "platesolve",
        defaults: "",
        params: &[
            f(
                "ra",
                "Right Ascension (deg):",
                0.0,
                360.0,
                0.0,
                0.01,
                4,
                "Centre of the field to look for; 0 with a declination of 0 is a blind solve",
            ),
            f(
                "dec",
                "Declination (deg):",
                -90.0,
                90.0,
                0.0,
                0.01,
                4,
                "Centre of the field to look for; 0 with a right ascension of 0 is a blind solve",
            ),
            f("radius", "Search Radius (deg):", 0.1, 180.0, 4.0, 0.5, 2, "Radius ASTAP looks around the given centre"),
            Param {
                key: "solver",
                label: "Solver Engine:",
                kind: ParamKind::Choice { options: &[("astap", "ASTAP"), ("native", "Native Solver")], default: "astap" },
                tooltip: "ASTAP solves with its own star database; the native solver matches the stars with Gaia (needs the centre and the scale, and the network)",
            },
            f(
                "pixelscale",
                "Pixel Scale (arcsec/px):",
                0.0,
                60.0,
                0.0,
                0.05,
                3,
                "Scale of the field, 206.265 * pixel size / focal length; 0 leaves it unknown",
            ),
        ],
    },
    // the engine SNRToolDialog: the two regions the measurement is taken on
    // picked on the image.
    ParamTable {
        command: "snr_tool",
        defaults: "-roi=0,0,0,0 -bg=0,0,0,0",
        params: &[
            text("roi", "Target Region:", "0,0,0,0", false, "The target, as x,y,width,height in pixels"),
            text("bg", "Background Region:", "0,0,0,0", false, "A region of empty sky, as x,y,width,height in pixels"),
        ],
    },
    // the engine NBExtractDialog: the mixing matrix of the two lines
    // the way they are extracted and
    // the weight each line gives to the least squares solution against the raw channel.
    ParamTable {
        command: "nbextract",
        defaults: "-matrix=1,0,0,1,0,0 -mode=nnls",
        params: &[
            text(
                "matrix",
                "Mixing Matrix:",
                "1,0,0,1,0,0",
                false,
                "What each of the three channels sees of the first line and of the second one",
            ),
            Param {
                key: "mode",
                label: "Extraction:",
                kind: ParamKind::Choice { options: NBEXTRACT_MODES, default: "nnls" },
                tooltip: "The least squares solution on its own, or blended with the raw channel the line dominates",
            },
            f("q1", "Weight Q1:", 0.0, 1.0, 0.5, 0.05, 2, "Weight of the least squares solution for the first line; empty asks the matrix"),
            f(
                "q2",
                "Weight Q2:",
                0.0,
                1.0,
                0.5,
                0.05,
                2,
                "Weight of the least squares solution for the second line; empty asks the matrix",
            ),
        ],
    },
    // the engine ImageCombineDialog: the second image
    // the blend and its opacity
    // and the two check
    // boxes of the dialog (work on the luminance, invert the mask).
    ParamTable {
        command: "image_combine",
        defaults: "-with= -mode=Blend -alpha=0.5",
        params: &[
            text("with", "Second Image:", "", false, "The image the first one is combined with"),
            Param {
                key: "mode",
                label: "Blend:",
                kind: ParamKind::Choice { options: COMBINE_MODE_LIST, default: "Blend" },
                tooltip: "How the two images are put together",
            },
            f("alpha", "Opacity:", 0.0, 1.0, 0.5, 0.05, 2, "How much of the blend is mixed back into the first image"),
            b(
                "luma",
                "Blend the Luminance",
                false,
                "Put the two luminances together and put the result back into the colour of the first image",
            ),
            b("invert", "Invert the Mask", false, "Take the mask the other way round"),
        ],
    },
    // the engine AddStarsDialog: the view of the stars alone
    // the blend and the ratio of the mix.
    ParamTable {
        command: "add_stars",
        defaults: "-with= -mode=Add -ratio=1",
        params: &[
            text("with", "Stars Only:", "", false, "The image holding the stars, on their own"),
            Param {
                key: "mode",
                label: "Blend:",
                kind: ParamKind::Choice { options: ADD_STARS_MODE_LIST, default: "Add" },
                tooltip: "Add the two images, or screen one over the other",
            },
            f("ratio", "Ratio:", 0.0, 1.0, 1.0, 0.05, 2, "How much of the blend is mixed into the starless view"),
        ],
    },
    ParamTable {
        command: "project_open",
        defaults: "-path=",
        params: &[text("path", "Project File:", "", false, "The .astrotproj file of the project to load")],
    },
    ParamTable {
        command: "project_save_as",
        defaults: "-path=",
        params: &[text("path", "Project File:", "", false, "Where the project is written, with the snapshots of the images")],
    },
    ParamTable {
        command: "project_delete",
        defaults: "-path=",
        params: &[text("path", "Project File:", "", false, "The project to remove with its snapshots; empty takes the open one")],
    },
    // the engine checkpoint: a named copy of the image kept inside the open project.
    ParamTable {
        command: "checkpoint_save",
        defaults: "-name=",
        params: &[text("name", "Checkpoint:", "", false, "What the copy of the image is called; empty takes the name of the image")],
    },
    // the engine Texture and Clarity dialog.
    ParamTable {
        command: "texture_clarity",
        defaults: "",
        params: &[
            f("texture", "Texture", -1.0, 1.0, 0.0, 0.01, 2, "Band of Gaussians added back to the image."),
            f("texture_radius", "Texture radius", 0.1, 10.0, 1.0, 0.1, 1, "Sigma of the narrower of the two Gaussians."),
            f("unsharp", "Unsharp", 0.0, 2.0, 0.0, 0.01, 2, "Amount of the unsharp mask."),
            f("unsharp_radius", "Unsharp radius", 0.1, 10.0, 2.0, 0.1, 1, "Sigma of the blur the unsharp mask takes away."),
            f("threshold", "Unsharp threshold", 0.0, 0.1, 0.0, 0.001, 3, "Differences below it are noise and stay where they are."),
            f("clarity", "Clarity", -1.0, 1.0, 0.0, 0.01, 2, "Local contrast held by the mask of the midtones."),
            f(
                "clarity_radius",
                "Clarity radius",
                0.1,
                1.0,
                1.0,
                0.1,
                1,
                "How wide a neighbourhood the clarity looks at; above one pixel it would go through the resampling of OpenCV, which is clamped.",
            ),
            f(
                "mask",
                "Mask of the midtones",
                0.0,
                1.0,
                1.0,
                0.01,
                2,
                "One keeps the clarity in the midtones only, zero lets it everywhere.",
            ),
        ],
    },
    // the engine SelectiveLuminanceCorrection dialog.
    ParamTable {
        command: "selective_lum",
        defaults: "",
        params: &[
            Param {
                key: "mode",
                label: "Color mode",
                kind: ParamKind::Choice {
                    options: &[
                        ("chroma", "Chroma (keeps the luminance)"),
                        (
                            "saturation",
                            "-mode={mode} -amount={amount} -bgfactor={bgfactor} -huecenter={huecenter} -huewidth={huewidth} -huesmooth={huesmooth} -huerange={huerange} -range={range} -strength={strength} -chromamode={chromamode} -curve={curve}",
                        ),
                    ],
                    default: "chroma",
                },
                tooltip: "Where the color adjustment is applied.",
            },
            f("lo", "Luminance low", 0.0, 1.0, 0.0, 0.01, 3, "Lower bound of the band of luminance."),
            f("hi", "Luminance high", 0.0, 1.0, 0.349, 0.01, 3, "Upper bound of the band of luminance."),
            f("smooth", "Feather", 0.0, 0.5, 0.05, 0.01, 3, "Width of the fade at the edges of the band."),
            Param {
                key: "blur",
                label: "Mask blur",
                kind: ParamKind::Int { min: 0, max: 150, default: 5 },
                tooltip: "Gaussian blur of the mask, in pixels; zero leaves the mask as it is.",
            },
            Param {
                key: "soft",
                label: "Soft mask",
                kind: ParamKind::Bool { default: false },
                tooltip: "Proportional selection: smooth shoulders instead of a band with hard edges.",
            },
            Param {
                key: "invert",
                label: "Invert mask",
                kind: ParamKind::Bool { default: false },
                tooltip: "Take everything outside the band instead of inside.",
            },
            f("intensity", "Intensity", 0.0, 2.0, 1.0, 0.05, 2, "Strength with which the mask lets the adjustments through."),
            f("cyan", "Cyan", -0.2, 0.2, 0.0, 0.005, 3, "Removes red."),
            f("magenta", "Magenta", -0.2, 0.2, 0.0, 0.005, 3, "Removes green."),
            f("yellow", "Yellow", -0.2, 0.2, 0.0, 0.005, 3, "Removes blue."),
            f("red", "Red", -0.2, 0.2, 0.0, 0.005, 3, "Adds to the red channel."),
            f("green", "Green", -0.2, 0.2, 0.0, 0.005, 3, "Adds to the green channel."),
            f("blue", "Blue", -0.2, 0.2, 0.0, 0.005, 3, "Adds to the blue channel."),
            f("luminance", "Luminance", -0.2, 0.2, 0.0, 0.005, 3, "Brightens or darkens inside the band."),
            f("chroma", "Chroma", -0.2, 0.2, 0.0, 0.005, 3, "Spreads the channels around their luminance."),
            f("saturation", "Saturation", -0.2, 0.2, 0.0, 0.005, 3, "Scales the saturation of the HSV conversion."),
            f("contrast", "Contrast", -0.2, 0.2, 0.0, 0.005, 3, "Sigmoid contrast anchored on the band."),
        ],
    },
    // TStar StretchDialog ("Auto Stretch" menu entry): statistical stretch.
    ParamTable {
        command: "stat_stretch",
        defaults: "",
        params: &[
            f("target_median", "Target Median", 0.01, 0.99, 0.25, 0.01, 2, "Target median brightness after stretch (0.25 = typical astro)"),
            f(
                "blackpoint_sigma",
                "Black Point Sigma",
                0.0,
                10.0,
                5.0,
                0.1,
                1,
                "Sigma multiplier for black point calculation (higher = darker backgrounds)",
            ),
            b("linked", "Link Channels", true, ""),
            b("no_black_clip", "No Clipping", false, ""),
            b("normalize", "Normalize", false, ""),
            b("apply_curves", "Apply S-Curve Boost", false, ""),
            f("curves_boost", "Curve Strength", 0.0, 1.0, 0.0, 0.05, 2, ""),
            b("hdr_compress", "HDR Highlight Compression", false, ""),
            f("hdr_amount", "Amount", 0.0, 1.0, 0.5, 0.05, 2, ""),
            f("hdr_knee", "Knee Point", 0.5, 0.99, 0.75, 0.01, 2, ""),
            b("luma_only", "Luminance-Only Mode", false, ""),
            Param {
                key: "luma_mode",
                label: "Formula",
                kind: ParamKind::IntChoice { options: &[(0, "Rec.709 (sRGB)"), (1, "Rec.601 (SD)"), (2, "Rec.2020 (HDR)")], default: 0 },
                tooltip: "",
            },
            b("high_range", "High-Range Rescaling (VeraLux)", false, ""),
            f("hr_pedestal", "Pedestal", 0.0, 0.05, 0.001, 0.001, 3, ""),
            f("hr_soft_ceil_pct", "Soft Ceiling %", 90.0, 99.9, 99.0, 0.1, 1, ""),
            f("hr_hard_ceil_pct", "Hard Ceiling %", 99.0, 100.0, 99.99, 0.01, 2, ""),
            f("hr_softclip_threshold", "Softclip Start", 0.9, 0.999, 0.98, 0.001, 3, ""),
        ],
    },
    // TStar HistogramStretchDialog: shadows / midtones / highlights.
    ParamTable {
        command: "mtf",
        defaults: "0 0.5 1",
        params: &[
            f("shadows", "Shadows", 0.0, 1.0, 0.0, 0.001, 4, ""),
            f("midtones", "Midtones", 0.0001, 0.9999, 0.5, 0.001, 4, ""),
            f("highlights", "Highlights", 0.0, 1.0, 1.0, 0.001, 4, ""),
        ],
    },
    // TStar SCNRDialog.
    ParamTable {
        command: "scnr",
        defaults: "",
        params: &[
            Param {
                key: "method",
                label: "Protection Method",
                kind: ParamKind::Choice {
                    options: &[
                        ("AverageNeutral", "Average Neutral"),
                        ("MaximumNeutral", "Maximum Neutral"),
                        ("MinimumNeutral", "Minimum Neutral"),
                        ("MaximumMask", "Maximum Mask"),
                        ("AdditiveMask", "Additive Mask"),
                    ],
                    default: "AverageNeutral",
                },
                tooltip: "",
            },
            f("amount", "Amount", 0.0, 1.0, 1.0, 0.1, 2, ""),
            Param {
                key: "channel",
                label: "Target Channel",
                kind: ParamKind::Choice {
                    options: &[
                        ("green", "Green (SCNR)"),
                        ("red", "Red"),
                        ("blue", "Blue"),
                        ("magenta", "Magenta"),
                        ("cyan", "Cyan"),
                        ("yellow", "Yellow"),
                    ],
                    default: "green",
                },
                tooltip: "The channel the cast is removed from; the CMY ones take out the complementary pair",
            },
            b("preserve", "Preserve Lightness", true, "Keep the CIE L* of every pixel"),
        ],
    },
    // TStar ContinuumSubtractionDialog: the continuum view and one factor per channel
    // (`x - continuum x factor`, TStar `src/algos/Narrowband.cpp`).
    ParamTable {
        command: "continuum_subtract",
        defaults: "continuum -factors=1,1,1",
        params: &[
            view("file", "Continuum View:", false, ""),
            text("factors", "Factors (R,G,B):", "1,1,1", false, "A single value applies to the three channels"),
        ],
    },
    // TStar BlinkComparatorDialog: the second image
    // the mode and the gain of the comparison.
    ParamTable {
        command: "blink_comparator",
        defaults: "rgb2",
        params: &[
            view("file", "Second Image:", false, ""),
            ichoice("mode", "Mode:", BLINK_MODES, 0),
            f("gain", "Gain:", 0.0, 10.0, 1.0, 0.1, 2, "Scale factor of the output"),
        ],
    },
    // TStar Align Channels: only the reference channel
    // which is the green one by default.
    // TStar AlignChannelsDialog: the reference image of the combo box and the detection
    // threshold of its registration engine. The model is a choice of its own
    // the one the
    // reference fixes: TStar estimates an affine homography and the dialog keeps `homography`.
    ParamTable {
        command: "align_channels",
        defaults: "-ref=1 -sigma=1 -ttype=homography",
        params: &[
            ichoice("ref", "Reference Channel:", ALIGN_CHANNELS, 1),
            f(
                "sigma",
                "Detection threshold (sigma):",
                0.1,
                20.0,
                1.0,
                0.1,
                1,
                "Threshold of the star detection: sigma x 5 x background noise (Pipeline -sigma)",
            ),
            Param {
                key: "ttype",
                label: "Transformation:",
                kind: ParamKind::Choice {
                    options: &[
                        ("shift", "Shift only"),
                        ("similarity", "Similarity (rotation)"),
                        ("affine", "Affine (rotation and scale)"),
                        ("homography", "Homography (perspective)"),
                    ],
                    default: "homography",
                },
                tooltip: "Model fitted between the stars of the channels",
            },
        ],
    },
    // TStar StarNetDialog: the linear image check box
    // the tile stride
    // the two reserved
    // parameters and the GPU preference of the settings.
    ParamTable {
        command: "starnet",
        defaults: "",
        params: &[
            i("stride", "Tile Stride:", 32, 1024, 256, "Size of the tiles StarNet++ processes at a time"),
            f("upsample", "Upscale Factor:", 0.5, 4.0, 1.0, 0.5, 2, "Reserved: scale factor applied before processing"),
            b("mask", "Generate Star Mask", false, "Reserved: keep a mask of the removed stars"),
        ],
    },
    // TStar GraXpertDialog: the operation
    // the single smoothing/strength value
    // the model and
    // the GPU preference restored from the settings.
    ParamTable {
        command: "graxpert",
        defaults: "",
        params: &[
            b("denoise", "Denoise", false, "Denoise instead of extracting the background"),
            f("smoothing", "Smoothing:", 0.0, 1.0, 1.0, 0.05, 2, "Smoothing of the background extraction"),
            f("strength", "Strength:", 0.0, 1.0, 0.5, 0.05, 2, "Strength of the denoising"),
            Param {
                key: "ai_version",
                label: "AI Model:",
                kind: ParamKind::Choice { options: GRAXPERT_AI_VERSIONS, default: "Latest (auto)" },
                tooltip: "Model of the denoising pass",
            },
            b("gpu", "Use GPU Acceleration", true, "Batch size 4 on the GPU, 1 on the CPU"),
        ],
    },
    // TStar RARDialog: the model file
    // the tiles it is run on and the execution provider.
    ParamTable {
        command: "rar",
        defaults: "",
        params: &[
            text("model", "ONNX Model:", "", false, "File of the model, downloaded from the releases of the tool"),
            i("patch", "Tile Size:", 64, 2048, 512, "Size of the tiles the model is fed with"),
            i("overlap", "Tile Overlap:", 0, 512, 64, "Overlap between two neighbouring tiles"),
            Param {
                key: "provider",
                label: "Execution Provider:",
                kind: ParamKind::Choice { options: RAR_PROVIDERS, default: "CPU" },
                tooltip: "Where the model is run",
            },
        ],
    },
    // TStar CosmicClarityDialog: the mode of the tool and the controls each mode shows.
    ParamTable {
        command: "cosmic_clarity",
        defaults: "",
        params: &[
            ichoice("mode", "Mode:", COSMIC_MODES, 0),
            Param {
                key: "sharpenmode",
                label: "Sharpen:",
                kind: ParamKind::Choice { options: COSMIC_SHARPEN_MODES, default: "Both" },
                tooltip: "What the sharpening acts upon",
            },
            b("autopsf", "Automatic PSF", true, "Estimate the PSF from the image"),
            f("psf", "Non-Stellar PSF:", 1.0, 8.0, 3.0, 0.1, 1, "Radius in pixels, used when the PSF is not estimated"),
            f("stellar", "Stellar Amount:", 0.0, 1.0, 0.5, 0.01, 2, "How much of the stellar sharpening is applied"),
            f("nonstellar", "Non-Stellar Amount:", 0.0, 1.0, 0.5, 0.01, 2, "How much of the non-stellar sharpening is applied"),
            b("separate_sharpen", "Sharpen Channels Separately", false, "Sharpen each channel on its own"),
            f("luma", "Denoise (Luminance):", 0.0, 1.0, 0.5, 0.01, 2, "Amount of the luminance denoising"),
            f("color", "Denoise (Color):", 0.0, 1.0, 0.5, 0.01, 2, "Amount of the chrominance denoising"),
            Param {
                key: "denoisemode",
                label: "Denoise Mode:",
                kind: ParamKind::Choice { options: COSMIC_DENOISE_MODES, default: "full" },
                tooltip: "Full colour or luminance only",
            },
            b("separate_denoise", "Denoise Channels Separately", false, "Denoise each channel on its own"),
            Param {
                key: "scale",
                label: "Scale Factor:",
                kind: ParamKind::Choice { options: COSMIC_SCALES, default: "2x" },
                tooltip: "Factor of the super-resolution",
            },
            Param {
                key: "satmode",
                label: "Satellite Mode:",
                kind: ParamKind::Choice { options: COSMIC_SAT_MODES, default: "full" },
                tooltip: "Remove the trails from the colour image or from its luminance",
            },
            b("sat_clip", "Clip Satellite Trail to 0.000", true, "The trail pixels are set to zero, so the stacking rejects them"),
            f("sat_sensitivity", "Clipping Sensitivity:", 0.01, 0.5, 0.1, 0.01, 2, "Lower values clip more of the trail (more aggressive)"),
            b("gpu", "Use GPU Acceleration", true, "Run the models on the GPU"),
        ],
    },
    // TStar `NewProjectDialog` + `StackingProject` ("New Project..." / "Open Project..." of the
    // Stacking menu): the only widget of each dialog is the project folder.
    ParamTable {
        command: "open_project",
        defaults: "",
        params: &[text(
            "dir",
            "Project Location:",
            "",
            false,
            "Folder of an existing project (it must contain .astrot_project.json); the Stacking dialog opens after a successful load",
        )],
    },
    // the engine `rcastro.py` `RCAstroDialog`: the product tab as a choice (BXT / SXT / NXT)
    // the
    // sliders of each panel with their exact ranges and defaults
    // and the common options.
    ParamTable {
        command: "rcastro",
        defaults: "",
        params: &[
            Param {
                key: "product",
                label: "Product",
                kind: ParamKind::Choice {
                    options: &[("bxt", "BlurXTerminator"), ("sxt", "StarXTerminator"), ("nxt", "NoiseXTerminator")],
                    default: "bxt",
                },
                tooltip: "The RC-Astro product tab (the BXT / SXT / NXT panels of the reference dialog)",
            },
            Param {
                key: "engine",
                label: "Compute Device:",
                kind: ParamKind::Choice {
                    options: &[("auto", "auto"), ("gpu", "gpu"), ("cpu", "cpu"), ("gpu0", "gpu0"), ("gpu1", "gpu1")],
                    default: "auto",
                },
                tooltip: "auto lets rc-astro pick the device; cpu always works (slow); gpuN selects a GPU (CLI 0.9.7+)",
            },
            text(
                "ml_version",
                "Model (ml_version, empty = Latest):",
                "",
                false,
                "BXT/NXT: --ml-version (CLI 0.9.8+); empty is the latest model",
            ),
            b(
                "correct_only",
                "Correct Only (PSF aberration correction without any sharpening)",
                false,
                "BXT: --correct-only; the star sliders are disabled",
            ),
            f("sharpen_stars", "Sharpen Stars (0 - 0.7):", 0.0, 0.7, 0.0, 0.01, 2, "BXT: --sharpen-stars"),
            f(
                "adjust_star_halos",
                "Adjust Star Halos (-0.5 - 0.5):",
                -0.5,
                0.5,
                0.0,
                0.01,
                2,
                "BXT: --adjust-star-halos, negative values widen the halos",
            ),
            b("auto_nsr", "Auto-detect nonstellar PSF (recommended)", true, "BXT: when off, the manual nonstellar PSF goes to the CLI"),
            f(
                "nonstellar_psf",
                "Manual Nonstellar PSF (0 - 8 px):",
                0.0,
                8.0,
                0.0,
                0.1,
                1,
                "BXT: --nonstellar-diameter (--nonstellar-radius on the older CLI)",
            ),
            f("sharpen_nonstellar", "Sharpen Nonstellar (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "BXT: --sharpen-nonstellar"),
            b("lp", "Lunar / planetary mode", false, "BXT: --lp (CLI 2.6.6+); the star sliders are pinned to zero"),
            b(
                "stars",
                "Also write stars-only image (original - starless)",
                true,
                "SXT: the stars-only image derived from (original, starless)",
            ),
            b(
                "unscreen",
                "Unscreen - recover star intensities lost to screening",
                false,
                "SXT: stars = (original - starless) / (1 - starless), clipped to 0..1",
            ),
            f(
                "overlap",
                "Tile Overlap (0 - 0.5):",
                0.0,
                0.5,
                0.2,
                0.01,
                2,
                "SXT: --overlap; higher values protect tile seams at the cost of time",
            ),
            Param {
                key: "mode",
                label: "Denoise Mode:",
                kind: ParamKind::Choice {
                    options: &[
                        ("simple", "Simple"),
                        ("ic", "Intensity && Color"),
                        ("freq", "Frequency"),
                        ("icfreq", "Intensity && Color by Frequency"),
                    ],
                    default: "simple",
                },
                tooltip: "NXT: which group of sliders reaches the run (the reference radio box)",
            },
            f("denoise", "Denoise (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "NXT simple mode: --denoise"),
            f(
                "denoise_intensity",
                "Denoise Intensity (0 - 1):",
                0.0,
                1.0,
                0.0,
                0.01,
                2,
                "NXT Intensity && Color mode: --denoise-intensity",
            ),
            f("denoise_color", "Denoise Color (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "NXT Intensity && Color mode: --denoise-color"),
            f("high_freq", "High-freq (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "NXT Frequency mode"),
            f("low_freq", "Low-freq (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "NXT Frequency mode"),
            f("intensity_high_freq", "Intensity High-freq (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "NXT Frequency mode"),
            f("intensity_low_freq", "Intensity Low-freq (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "NXT Frequency mode"),
            f("color_high_freq", "Color High-freq (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "NXT Frequency mode"),
            f("color_low_freq", "Color Low-freq (0 - 1):", 0.0, 1.0, 0.0, 0.01, 2, "NXT Frequency mode"),
            f(
                "frequency_scale",
                "Frequency Scale (1 - 100 px):",
                1.0,
                100.0,
                5.0,
                0.1,
                1,
                "NXT Frequency mode: --frequency-scale when it differs from 5.0",
            ),
            f("iterations", "Iterations (1 - 5):", 1.0, 5.0, 2.0, 0.5, 1, "NXT: --iterations when it differs from 2.0"),
            b("overwrite", "Overwrite existing output files", true, "Pass --overwrite to the CLI"),
        ],
    },
    // TStar BinningDialog: the mean of each block
    // summed in double precision (TStar
    // `ImageBuffer::bin`); the engine `binxy` divides in the sample type instead.
    ParamTable {
        command: "binning",
        defaults: "2",
        params: &[Param {
            key: "factor",
            label: "Binning Factor",
            kind: ParamKind::IntChoice { options: &[(2, "2x2"), (3, "3x3"), (4, "4x4")], default: 2 },
            tooltip: "",
        }],
    },
    // TStar BinningDialog.
    ParamTable {
        command: "binxy",
        defaults: "2",
        params: &[
            Param {
                key: "factor",
                label: "Binning Factor",
                kind: ParamKind::IntChoice { options: &[(2, "2x2"), (3, "3x3")], default: 2 },
                tooltip: "",
            },
            b("sum", "Sum (instead of average)", false, ""),
        ],
    },
    // Upscale / resample: TStar UpscaleDialog asks for the new width and length, keeps the aspect
    // ratio and offers the same four interpolations.
    ParamTable {
        command: "resample",
        defaults: "2 -interp=lanczos4",
        params: &[
            i("width", "New Width:", 0, 32768, 0, "A width on its own derives the height from the aspect ratio; 0 keeps the scale factor"),
            i(
                "height",
                "New Height:",
                0,
                32768,
                0,
                "A height on its own derives the width from the aspect ratio; 0 keeps the scale factor",
            ),
            f("factor", "Scale factor", 0.3, 5.0, 2.0, 0.1, 2, "Pipeline accepts factors in (0.2, 5]"),
            // TStar UpscaleDialog: the same four methods, Lanczos4 by default.
            Param {
                key: "interp",
                label: "Interpolation",
                kind: ParamKind::Choice {
                    options: &[
                        ("Nearest", "Nearest Neighbor"),
                        ("Bilinear", "Bilinear (fast)"),
                        ("Bicubic", "Bicubic (precise)"),
                        ("Lanczos4", "Lanczos4 (best quality)"),
                    ],
                    default: "Lanczos4",
                },
                tooltip: "",
            },
            b("clamp", "Clamp (de-ringing)", true, ""),
        ],
    },
    // Crop (TStar frame: y counted from the top row, as in TStar viewer).
    ParamTable {
        command: "crop",
        defaults: "0 0 1 1 -frame=topdown",
        params: &[
            i("x", "X", 0, 100_000, 0, "Left column"),
            i("y", "Y", 0, 100_000, 0, "Top row (viewer frame)"),
            i("w", "Width", 1, 100_000, 100, ""),
            i("h", "Height", 1, 100_000, 100, ""),
        ],
    },
    // TStar MagentaCorrectionDialog: amount (mod B) 0..1
    // luma threshold 0..1.
    ParamTable {
        command: "magenta_correction",
        defaults: "",
        params: &[
            f("amount", "Amount (Mod B):", 0.0, 1.0, 0.5, 0.05, 2, ""),
            f("threshold", "Luma Threshold:", 0.0, 1.0, 0.1, 0.01, 2, ""),
            b("starmask", "Restrict to Stars (Star Mask)", false, "Only the stars are corrected; the luma threshold is not used"),
        ],
    },
    // TStar SaturationDialog: amount and BG factor sliders /100
    // hue sliders in degrees.
    ParamTable {
        command: "saturation",
        defaults: "",
        params: &[
            Param {
                key: "mode",
                label: "Model",
                kind: ParamKind::Choice {
                    options: &[
                        ("Dialog", "Dialog: hue window weighted by luminance"),
                        ("Pipeline", "Pipeline: HSL with a hue range index"),
                        ("Luminance", "Scaled by the local luminance"),
                        ("Selective", "One hue band, soft edges"),
                        ("Chroma", "Saturation or chroma by hue curve"),
                        ("Factor", "One factor about the Rec. 709 luminance"),
                    ],
                    default: "Dialog",
                },
                tooltip: "Each model keeps the kernel of the suite it comes from",
            },
            f("amount", "Amount:", 0.0, 5.0, 1.0, 0.01, 2, ""),
            f("bgfactor", "BG Factor:", 0.0, 5.0, 1.0, 0.01, 2, ""),
            f("huecenter", "Hue Center:", 0.0, 360.0, 0.0, 1.0, 0, ""),
            f("huewidth", "Hue Width:", 0.0, 360.0, 360.0, 1.0, 0, ""),
            f("huesmooth", "Hue Smooth:", 0.0, 180.0, 30.0, 1.0, 0, ""),
            i("huerange", "Hue Range Index:", 0, 6, 6, "Pipeline hue range 0..6 (6 is the whole wheel)"),
            f("range", "Selective Range:", 0.0, 360.0, 30.0, 1.0, 1, "Half width of the selective hue band, in degrees"),
            f("strength", "Curve Strength:", 0.0, 4.0, 1.0, 0.01, 2, "Strength of the chroma curve"),
            i("chromamode", "Curve Space:", 0, 1, 0, "0 saturation (HSV), 1 chroma (Lab)"),
            text("curve", "Hue Curve:", "", false, "Points as hue:multiplier, hue in 0..1"),
        ],
    },
    // TStar TemperatureTintDialog: two sliders -100..100
    // shadows/highlights protection.
    ParamTable {
        command: "temperature_tint",
        defaults: "",
        params: &[
            i("temperature", "Temperature:", -100, 100, 0, ""),
            i("tint", "Tint:", -100, 100, 0, ""),
            b(
                "protect",
                "Protect Shadows/Highlights",
                true,
                "When enabled, near-black and near-white pixels are protected from colour casts",
            ),
        ],
    },
    // TStar ExtractLuminanceDialog: method combo (custom weights and noise keep their defaults).
    ParamTable {
        command: "extract_luminance",
        defaults: "",
        params: &[Param {
            key: "method",
            label: "Method:",
            kind: ParamKind::IntChoice {
                options: &[
                    (0, "Rec. 709 (Standard)"),
                    (1, "Rec. 601"),
                    (2, "Rec. 2020"),
                    (3, "Average (Equal)"),
                    (4, "Max"),
                    (5, "Median"),
                    (6, "SNR (Noise Weighted)"),
                    (7, "Custom / Sensor"),
                ],
                default: 0,
            },
            tooltip: "",
        }],
    },
    // TStar StarStretchDialog: stretch slider 0..800 (/100)
    // colour boost 0..200 (/100)
    // SCNR.
    ParamTable {
        command: "star_stretch",
        defaults: "",
        params: &[
            f("amount", "Stretch Amount:", 0.0, 8.0, 5.0, 0.01, 2, ""),
            f("boost", "Color Boost:", 0.0, 2.0, 1.0, 0.01, 2, ""),
            b("scnr", "Remove Green via SCNR (Optional)", false, ""),
        ],
    },
    // TStar MultiscaleDecompDialog global settings (per-layer table: -layerN= words).
    ParamTable {
        command: "multiscale_decomp",
        defaults: "",
        params: &[
            i("layers", "Layers:", 1, 10, 4, ""),
            f("sigma", "Base sigma:", 0.3, 5.0, 1.0, 0.1, 2, ""),
            Param {
                key: "mode",
                label: "Mode:",
                kind: ParamKind::IntChoice { options: &[(0, "Soft Thresholding"), (1, "Linear")], default: 0 },
                tooltip: "",
            },
            b("residual", "Residual", true, ""),
        ],
    },
    // TStar WavescaleHDRDialog ("Wavescale HDR", 1100x550): Scales 2..10 (5)
    // Compression
    // 10..500 (/100, 1.50)
    // Mask Gamma 10..1000 (/100, 5.00)
    // Dimming Gamma 50..300 (/100,
    // 1.00) and the Opacity slider 0..100 (/100) that blends the result with the source.
    ParamTable {
        command: "wavescale_hdr",
        defaults: "-scales=5 -compression=1.5 -mask_gamma=5 -dim_gamma=1 -opacity=1",
        params: &[
            i("scales", "Scales:", 2, 10, 5, "Number of a trous wavelet planes"),
            f("compression", "Compression:", 0.1, 5.0, 1.5, 0.01, 2, "Strength applied to the coarse scales"),
            f("mask_gamma", "Mask Gamma:", 0.1, 10.0, 5.0, 0.01, 2, "Gamma of the luminance protection mask"),
            f("dim_gamma", "Dimming Gamma:", 0.5, 3.0, 1.0, 0.01, 2, "Gamma of the final dimming curve"),
            f("opacity", "Opacity:", 0.0, 1.0, 1.0, 0.01, 2, "Blend of the result with the original image"),
        ],
    },
    // The blur family. TStar has no dialog for any of these
    // so the schema is built from the
    // command arguments themselves
    // with the engine's own ranges (level 0 to 65535, sigma positive).
    ParamTable {
        command: "unsharp",
        defaults: "1.0 1.0",
        params: &[
            f("sigma", "Sigma", 0.01, 50.0, 1.0, 0.1, 2, "Standard deviation of the blur that is subtracted"),
            f("amount", "Amount", 0.0, 10.0, 1.0, 0.1, 2, "Strength of the sharpening (0 is the plain blur of gauss)"),
        ],
    },
    ParamTable {
        command: "gauss",
        defaults: "1.0",
        params: &[f("sigma", "Sigma", 0.01, 50.0, 1.0, 0.1, 2, "Standard deviation of the Gaussian blur")],
    },
    ParamTable {
        command: "ddp",
        defaults: "1000 1.0 1.0",
        params: &[
            f("level", "Level", 0.0, 65535.0, 1000.0, 1.0, 0, "Threshold of the division, on the sixteen-bit range"),
            f("coeff", "Coefficient", 0.0, 10.0, 1.0, 0.1, 2, "Multiplier applied to the result"),
            f("sigma", "Sigma", 0.01, 50.0, 1.0, 0.1, 2, "Standard deviation of the blur that flattens the background"),
        ],
    },
    ParamTable {
        command: "clahe",
        defaults: "2.0 8",
        params: &[
            f("clip", "Clip Limit", 0.01, 50.0, 2.0, 0.01, 2, "Contrast limit of every tile histogram"),
            i("size", "Grid Size", 1, 128, 8, "Number of tiles along each axis (displayed as NxN)"),
            f("opacity", "Opacity", 0.0, 100.0, 100.0, 1.0, 0, "Blend the processed result with the original, from 0% to 100%"),
        ],
    },
    ParamTable {
        command: "background_neutralization",
        defaults: "-left=0 -top=0 -width=0 -height=0",
        params: &[
            i("left", "Left", 0, 65535, 0, "Column the sample rectangle starts at"),
            i("top", "Top", 0, 65535, 0, "Row the sample rectangle starts at"),
            i("width", "Width", 0, 65535, 0, "Width of the rectangle; the whole image when it is zero"),
            i("height", "Height", 0, 65535, 0, "Height of the rectangle; the whole image when it is zero"),
        ],
    },
    ParamTable {
        command: "selective_color",
        defaults: "-huestart=0 -hueend=360 -smoothness=10 -minchroma=0.05 -intensity=1",
        params: &[
            f("huestart", "Hue start", 0.0, 360.0, 0.0, 1.0, 0, "First hue of the range the mask keeps, in degrees"),
            f("hueend", "Hue end", 0.0, 360.0, 360.0, 1.0, 0, "Last hue of the range, walking forwards from the start"),
            f("smoothness", "Smoothness", 0.0, 60.0, 10.0, 1.0, 2, "Degrees of ramp on either side of the range"),
            f("minchroma", "Minimum chroma", 0.0, 1.0, 0.05, 0.05, 2, "Pixels greyer than this are left out of the mask"),
            f("intensity", "Intensity", 0.0, 2.0, 1.0, 0.1, 2, "Strength of the mask, one being all of it"),
            b("invert", "Invert mask", false, "Work on the hues outside the range instead of inside"),
            b("show_mask", "Show Mask", false, "The image is replaced by the hue mask, in grey"),
            f("cyan", "Cyan", -100.0, 100.0, 0.0, 1.0, 0, "Red channel: cyan subtracts, red adds"),
            f("magenta", "Magenta", -100.0, 100.0, 0.0, 1.0, 0, "Green channel: magenta subtracts, green adds"),
            f("yellow", "Yellow", -100.0, 100.0, 0.0, 1.0, 0, "Blue channel: yellow subtracts, blue adds"),
            f("red", "Red", -100.0, 100.0, 0.0, 1.0, 0, "Added to the red channel"),
            f("green", "Green", -100.0, 100.0, 0.0, 1.0, 0, "Added to the green channel"),
            f("blue", "Blue", -100.0, 100.0, 0.0, 1.0, 0, "Added to the blue channel"),
            f("luminance", "Luminance", -100.0, 100.0, 0.0, 1.0, 0, "Added to the three channels alike"),
            f("saturation", "Saturation", -100.0, 100.0, 0.0, 1.0, 0, "Saturation around the grey of the pixel"),
            f("contrast", "Contrast", -100.0, 100.0, 0.0, 1.0, 0, "Contrast around middle grey"),
        ],
    },
    ParamTable {
        command: "crop_rotate",
        defaults: "-left=0 -top=0 -width=0 -height=0 -angle=0",
        params: &[
            i("left", "Left", -65535, 65535, 0, "Column the crop starts at, clamped to the image"),
            i("top", "Top", -65535, 65535, 0, "Row the crop starts at, clamped to the image"),
            i("width", "Width", 0, 65535, 0, "Width of the crop; no crop at all when it is zero"),
            i("height", "Height", 0, 65535, 0, "Height of the crop; no crop at all when it is zero"),
            f("angle", "Angle", -180.0, 180.0, 0.0, 0.1, 1, "Degrees clockwise, ignored below a tenth"),
            Param {
                key: "aspect",
                label: "Aspect Ratio:",
                kind: ParamKind::Choice {
                    options: &[
                        ("-1", "Free"),
                        ("1", "1:1 (Square)"),
                        ("1.5", "3:2"),
                        ("0.6666", "2:3"),
                        ("1.3333", "4:3"),
                        ("0.75", "3:4"),
                        ("1.7777", "16:9"),
                        ("0.5625", "9:16"),
                    ],
                    default: "-1",
                },
                tooltip: "Ratio the crop rectangle keeps while it is drawn",
            },
            b("rotated", "Turn the crop rectangle", false, "The rectangle is turned by the angle instead of rotating the cropped image"),
        ],
    },
    // TStar ContinuumSubtractionDialog pipeline (`ChannelOps::continuumSubtractFull`): the image is the
    // narrowband frame, `file` the continuum frame.
    ParamTable {
        command: "continuum_pipeline",
        defaults: "continuum",
        params: &[
            view("file", "Continuum frame", false, "The continuum frame the narrowband one is cleaned with"),
            f("q", "Q-Factor", 0.1, 2.0, 0.8, 0.05, 2, "Scale of the broadband subtraction"),
            f("threshold", "WB Star Threshold", 0.5, 50.0, 5.0, 0.5, 1, "Sigma threshold of the stars that balance the colours"),
            b("linear", "Output Linear Image Only", true, "Leave the result linear; unchecked, it is stretched"),
            f("target", "Target median", 0.01, 0.99, 0.25, 0.01, 2, "Median of the stretched result"),
            f("curves", "Curves Boost", 0.0, 1.0, 0.5, 0.05, 2, "Strength of the curves step of the stretched result"),
        ],
    },
    // TStar StarAnalysisDialog: the sigma threshold of the slider (1 to 20, 5 at the start).
    ParamTable {
        command: "star_stats",
        defaults: "-sigma=5 -minarea=5",
        params: &[
            f("sigma", "Threshold (Sigma)", 1.0, 20.0, 5.0, 1.0, 0, "Detection threshold over the background noise"),
            i("minarea", "Minimum area", 1, 10000, 5, "Smallest connected region that counts as a star"),
        ],
    },
    ParamTable {
        command: "star_analysis",
        defaults: "-channel=-1 -list",
        params: &[
            ichoice("channel", "Channel", &[(-1, "Luminance (green of a colour image)"), (0, "Red"), (1, "Green"), (2, "Blue")], -1),
            b("list", "Print the stars", true, "One line per star: centre, brightness, radius and colour"),
        ],
    },
    ParamTable {
        command: "annotate",
        defaults: "-grid=off -grid_step=15 -compass=off -scalebar=off -reticle=off -font=0.02 -out=",
        params: &[
            b("grid", "Equatorial grid", false, "Draw the right ascension and declination grid"),
            f("grid_step", "Grid step (deg)", 0.01, 90.0, 15.0, 0.5, 2, "Spacing of the grid lines"),
            b("compass", "Compass", false, "North and east arrows, oriented with the world solution of the frame"),
            text("scalebar", "Scale bar", "off", false, "off, auto or a length in arcseconds"),
            b("reticle", "Reticle", false, "Axes and thirds of the frame"),
            f("font", "Text size", 0.005, 0.2, 0.02, 0.001, 3, "Height of the labels as a fraction of the shorter side of the frame"),
            Param {
                key: "out",
                label: "Output file",
                kind: ParamKind::Path { optional: true },
                tooltip: "Write the annotated frame to this file instead of replacing the image",
            },
        ],
    },
    // Multiframe deconvolution: the frames share the signal but not the noise, so the window takes
    // the frames or one sequence file and gives the shape of the point spread function.
    ParamTable {
        command: "mfdeconv",
        defaults: "lights_ -psf=auto -iters=20 -combine=mean -out=mfdeconv",
        params: &[
            text(
                "frames",
                "Frames or sequence:",
                "lights_",
                true,
                "One frame per line, or a sequence file: they must all have the same size",
            ),
            text(
                "psf",
                "Point spread function:",
                "auto",
                false,
                "auto measures the median star of every frame; a number is a Gaussian sigma in pixels; a file name is a kernel",
            ),
            i("iters", "Iterations:", 1, 500, 20, "Richardson-Lucy iterations of every frame"),
            Param {
                key: "combine",
                label: "Combination:",
                kind: ParamKind::Choice { options: &[("mean", "Mean"), ("median", "Median")], default: "mean" },
                tooltip: "How the deconvolved frames are combined: the median rejects the pixels a single frame gets wrong",
            },
            Param {
                key: "out",
                label: "Output file",
                kind: ParamKind::Path { optional: true },
                tooltip: "Where the deconvolved frame is written; empty writes mfdeconv.fit in the working folder",
            },
        ],
    },
    // The tool windows of the analysis suite: each one has a single panel of options.
    ParamTable {
        command: "aavso_export",
        defaults: "light_curve.dat -target=TARGET -ra=0 -dec=0 -obscode=XXX -filter=CV -chart=na -kname=na -kmag=0 -out=aavso_report.txt",
        params: &[
            Param { key: "input", label: "Light curve:", kind: ParamKind::Path { optional: false }, tooltip: "" },
            text("target", "Target name:", "TARGET", false, "The AAVSO designation of the star"),
            f("ra", "Right ascension:", 0.0, 360.0, 0.0, 0.5, 4, "Degrees"),
            f("dec", "Declination:", -90.0, 90.0, 0.0, 0.5, 4, "Degrees"),
            text("obscode", "Observer code:", "XXX", false, "The AAVSO code of the observer"),
            text("filter", "Filter:", "CV", false, "CV, V, B, TG, TR or TB"),
            text("chart", "Chart:", "na", false, "The chart of the comparison stars"),
            text("kname", "Check star:", "na", false, "Designation of the check star"),
            f("kmag", "Check magnitude:", -30.0, 40.0, 0.0, 0.01, 3, "0 leaves the column at na"),
            Param { key: "out", label: "Output file", kind: ParamKind::Path { optional: false }, tooltip: "" },
        ],
    },
    ParamTable {
        command: "field_rotation",
        defaults: "-lat=45 -az=90 -alt=45 -ra=0 -dec=0 -lon=0 -date= -exposure=600 -sw=36 -sh=24 -pitch=3.76 -maxpix=1",
        params: &[
            f("lat", "Latitude:", -90.0, 90.0, 45.0, 0.1, 4, "North positive"),
            f("az", "Azimuth:", 0.0, 360.0, 90.0, 0.5, 3, "From the north through the east; empty follows the coordinates"),
            f("alt", "Altitude:", -90.0, 90.0, 45.0, 0.5, 3, ""),
            f("ra", "Right ascension:", 0.0, 360.0, 0.0, 0.5, 4, "Degrees, used when the azimuth is empty"),
            f("dec", "Declination:", -90.0, 90.0, 0.0, 0.5, 4, "Degrees, used when the azimuth is empty"),
            f("lon", "Longitude:", -180.0, 180.0, 0.0, 0.1, 4, "East positive"),
            text("date", "Universal time:", "", false, "YYYY-MM-DDThh:mm:ss; empty reads the clock"),
            f("exposure", "Exposure (s):", 0.0, 86_400.0, 600.0, 1.0, 1, ""),
            f("sw", "Sensor width (mm):", 1.0, 200.0, 36.0, 0.1, 2, ""),
            f("sh", "Sensor height (mm):", 1.0, 200.0, 24.0, 0.1, 2, ""),
            f("pitch", "Pixel pitch (um):", 0.5, 30.0, 3.76, 0.01, 2, ""),
            f("maxpix", "Corner motion (px):", 0.1, 10.0, 1.0, 0.1, 1, ""),
        ],
    },
    ParamTable {
        command: "orbit_explorer",
        defaults: "-name=body -a=2.77 -e=0.0785 -i=10.59 -node=80.3 -argp=73.6 -m=77.4 -epoch=2460000.5 -jd=2460000.5 -n=0 -track=0",
        params: &[
            text("name", "Body:", "body", false, "Name of the body in the report"),
            f("a", "Semi-major axis (AU):", 0.01, 1000.0, 2.77, 0.01, 6, ""),
            f("e", "Eccentricity:", 0.0, 0.999, 0.0785, 0.001, 6, "Below one"),
            f("i", "Inclination (deg):", 0.0, 180.0, 10.59, 0.1, 5, ""),
            f("node", "Ascending node (deg):", 0.0, 360.0, 80.3, 0.1, 5, ""),
            f("argp", "Argument of perihelion (deg):", 0.0, 360.0, 73.6, 0.1, 5, ""),
            f("m", "Mean anomaly (deg):", 0.0, 360.0, 77.4, 0.1, 5, "At the epoch"),
            f("epoch", "Epoch (JD):", 2_000_000.0, 3_000_000.0, 2_460_000.5, 1.0, 5, ""),
            f("jd", "Date (JD):", 2_000_000.0, 3_000_000.0, 2_460_000.5, 1.0, 5, ""),
            f("n", "Mean motion (deg/day):", 0.0, 10.0, 0.0, 0.000_001, 6, "0 follows k / a^1.5"),
            f("track", "Track (days):", 0.0, 400.0, 0.0, 0.5, 2, "0 writes no track"),
        ],
    },
    ParamTable {
        command: "psf_viewer",
        defaults: "-stars=60 -size=0 -out=psf.fit",
        params: &[
            i("stars", "Stars:", 1, 500, 60, "How many of the brightest stars are combined"),
            i("size", "Patch:", 0, 65, 0, "Side of the patch in pixels; 0 follows the stars"),
            Param { key: "out", label: "Output file", kind: ParamKind::Path { optional: false }, tooltip: "" },
        ],
    },
    ParamTable {
        command: "soft_proof",
        defaults: "-profile= -intent=relative -proof_intent=relative -bpc=on -gamut=off -paper=neutral -saturation=0.85 -black=0.02 -white=0.98 -strength=1",
        params: &[
            Param {
                key: "paper",
                label: "Paper:",
                kind: ParamKind::Choice { options: &[("neutral", "Neutral"), ("warm", "Warm"), ("cool", "Cool")], default: "neutral" },
                tooltip: "Colour of the paper the print lands on",
            },
            f("saturation", "Ink saturation:", 0.0, 1.5, 0.85, 0.01, 2, "1 keeps the colours"),
            f("black", "Black point:", 0.0, 0.5, 0.02, 0.005, 3, ""),
            f("white", "White point:", 0.5, 1.0, 0.98, 0.005, 3, ""),
            f("strength", "Strength:", 0.0, 1.0, 1.0, 0.05, 2, "0 leaves the frame untouched"),
            text("profile", "Proof profile:", "", false, "An ICC file or a built-in profile; empty keeps the paper model"),
            Param {
                key: "intent",
                label: "Intent:",
                kind: ParamKind::Choice {
                    options: &[
                        ("perceptual", "Perceptual"),
                        ("relative", "Relative colorimetric"),
                        ("saturation", "Saturation"),
                        ("absolute", "Absolute colorimetric"),
                    ],
                    default: "relative",
                },
                tooltip: "Rendering intent of the frame into the profile",
            },
            Param {
                key: "proof_intent",
                label: "Proof intent:",
                kind: ParamKind::Choice {
                    options: &[
                        ("perceptual", "Perceptual"),
                        ("relative", "Relative colorimetric"),
                        ("saturation", "Saturation"),
                        ("absolute", "Absolute colorimetric"),
                    ],
                    default: "relative",
                },
                tooltip: "Rendering intent of the medium back to the screen",
            },
            b("bpc", "Black point compensation:", true, "Map the black of the frame onto the black of the medium"),
            Param {
                key: "gamut",
                label: "Gamut check:",
                kind: ParamKind::Choice { options: &[("off", "Off"), ("proof", "Proof")], default: "off" },
                tooltip: "Paint the pixels the medium cannot hold",
            },
        ],
    },
    ParamTable {
        command: "measurement_regions",
        defaults: "-corners=0,0;10,0;10,10 -load= -name=region -radius=6 -out=regions.txt -measure=regions.csv",
        params: &[
            text("corners", "Corners (px):", "0,0;10,0;10,10", false, "x,y pairs of the corners on this frame"),
            Param { key: "load", label: "Stored regions", kind: ParamKind::Path { optional: true }, tooltip: "" },
            text("name", "Name:", "region", false, ""),
            f("radius", "Aperture radius (px):", 0.5, 100.0, 6.0, 0.5, 2, ""),
            Param { key: "out", label: "Region file", kind: ParamKind::Path { optional: false }, tooltip: "" },
            Param { key: "measure", label: "Measurement table", kind: ParamKind::Path { optional: false }, tooltip: "" },
        ],
    },
    ParamTable {
        command: "flythrough",
        defaults: "-fromx=0 -fromy=0 -fromzoom=4 -tox=0 -toy=0 -tozoom=1 -frames=60 -size=0 -prefix=flythrough -out=flythrough",
        params: &[
            f("fromx", "Start X:", 0.0, 100_000.0, 0.0, 1.0, 2, ""),
            f("fromy", "Start Y:", 0.0, 100_000.0, 0.0, 1.0, 2, ""),
            f("fromzoom", "Start zoom:", 0.05, 64.0, 4.0, 0.05, 3, "Source pixels per output pixel"),
            f("tox", "End X:", 0.0, 100_000.0, 0.0, 1.0, 2, ""),
            f("toy", "End Y:", 0.0, 100_000.0, 0.0, 1.0, 2, ""),
            f("tozoom", "End zoom:", 0.05, 64.0, 1.0, 0.05, 3, ""),
            i("frames", "Frames:", 2, 2000, 60, ""),
            i("size", "Frame size (px):", 0, 8192, 0, "0 keeps the size of the source"),
            text("prefix", "File prefix:", "flythrough", false, ""),
            Param { key: "out", label: "Output folder", kind: ParamKind::Path { optional: false }, tooltip: "" },
        ],
    },
    ParamTable {
        command: "star_halo_removal",
        defaults: "-level=0 -linear=off",
        params: &[
            i(
                "level",
                "Reduction level",
                0,
                3,
                0,
                "0 Extra Low, 1 Low, 2 Medium, 3 High: the fraction of the smooth excess the tool takes away",
            ),
            b(
                "linear",
                "Linear input",
                false,
                "The frame is linear data: the mask is evaluated after a 1/5 power and the result returns to the linear domain",
            ),
        ],
    },
    ParamTable {
        command: "aberration_inspector",
        defaults: "-grid=3 -crop=64",
        params: &[
            i("grid", "Grid", 1, 5, 3, "Regions per side; three of them are named after their corner, as AstroT does"),
            i("crop", "Region size", 32, 4096, 64, "Side of every square region, at most half of the shorter side"),
        ],
    },
    // TStar StarRecompositionDialog (900x500): the starless view is the current image
    // the
    // stars-only view is the layer
    // and the stretch applied to it: mode
    // colour method and
    // blending (only the independent method is ported)
    // Stretch Factor (D) 0..10 step 0.01

    // Local Intensity (B) 0..15
    // Symmetry Point (SP) 0..1 step 0.001.
    // TStar AlignChannelsDialog: Allow Rotation, Allow Scale and the Detection Threshold (2 to 20).
    ParamTable {
        command: "align_views",
        defaults: "reference -rotation=1 -scale=0 -sigma=4",
        params: &[
            view("file", "Reference:", false, ""),
            b("rotation", "Allow Rotation", true, ""),
            b("scale", "Allow Scale", false, ""),
            f("sigma", "Detection Threshold:", 2.0, 20.0, 4.0, 0.5, 1, ""),
        ],
    },
    ParamTable {
        command: "star_recomposition",
        defaults: "stars -stretch=0 -b=0 -sp=0",
        params: &[
            view("file", "Stars-Only View:", false, ""),
            Param { key: "mode", label: "Stretch Mode:", kind: ParamKind::IntChoice { options: GHS_MODE_INDEX, default: 0 }, tooltip: "" },
            Param {
                key: "color",
                label: "Color Method:",
                kind: ParamKind::IntChoice { options: GHS_COLOUR_INDEX, default: 0 },
                tooltip: "",
            },
            Param {
                key: "clip",
                label: "Color Blending:",
                kind: ParamKind::IntChoice { options: GHS_CLIP_INDEX, default: 0 },
                tooltip: "",
            },
            f("stretch", "Stretch Factor (D):", 0.0, 10.0, 0.0, 0.01, 3, ""),
            f("b", "Local Intensity (B):", 0.0, 15.0, 0.0, 0.01, 3, ""),
            f("sp", "Symmetry Point (SP):", 0.0, 1.0, 0.0, 0.001, 3, "Only the generalized and inverse hyperbolic stretches use it"),
        ],
    },
    // TStar PCCDialog: the catalogue is always Gaia DR3
    // the only option of the window is
    // Background Neutralization; the catalogue of the command adds the other TAP tables and
    // the offline file route used by the scripts.
    ParamTable {
        command: "pcc",
        defaults: "-catalog=gaia",
        params: &[
            Param {
                key: "catalog",
                label: "Catalogue",
                kind: ParamKind::Choice {
                    options: &[
                        ("gaia", "Gaia DR3 (AstroT default)"),
                        ("gaiadr3", "Gaia DR3 through VizieR"),
                        ("apass", "APASS"),
                        ("nomad", "NOMAD"),
                        ("tycho2", "Tycho-2"),
                        ("bsc", "Bright Star Catalogue"),
                        ("ppmxl", "PPMXL"),
                        ("gcvs", "GCVS variables"),
                        ("vsx", "VSX variables"),
                        ("varisum", "Varisum"),
                        ("pgc", "PGC (HyperLEDA)"),
                        ("hyperleda", "HyperLEDA (PGC)"),
                        ("simbad", "SIMBAD"),
                        ("local", "Local CSV (-catfile)"),
                    ],
                    default: "gaia",
                },
                tooltip: "",
            },
            text("catfile", "Local catalogue CSV", "", false, "ra,dec,bv,teff or ra,dec,bp_rp,teff"),
            b("neutralize", "Background Neutralization", true, "Offset the background of the three channels to their mean"),
            f("limitmag", "Magnitude limit", 0.0, 25.0, 20.0, 0.1, 1, "Faintest catalogue star of the query"),
            f("radius", "Field radius (deg)", 0.01, 3.0, 1.0, 0.05, 2, "Radius of the catalogue query around the centre"),
        ],
    },
    // The offline catalogue search over the annotation set and the object list.
    ParamTable {
        command: "catalog_search",
        defaults: "-catalog=messier -name=M42",
        params: &[
            Param {
                key: "catalog",
                label: "Catalogue",
                kind: ParamKind::Choice {
                    options: &[
                        ("all", "All catalogues"),
                        ("messier", "Messier"),
                        ("ngc", "NGC"),
                        ("ic", "IC"),
                        ("ldn", "LDN"),
                        ("sh2", "Sharpless 2"),
                        ("stars", "Named stars"),
                        ("constellations", "Constellation lines"),
                        ("constellationsnames", "Constellation names"),
                        ("pgc", "PGC (HyperLEDA)"),
                        ("celestial", "astrometric object list"),
                    ],
                    default: "all",
                },
                tooltip: "",
            },
            text("name", "Object name", "M42", false, "Designation or alias, compared without spaces and dashes"),
            f("ra", "Right ascension (deg)", 0.0, 360.0, 0.0, 0.01, 4, "Cone search centre"),
            f("dec", "Declination (deg)", -90.0, 90.0, 0.0, 0.01, 4, "Cone search centre"),
            f("radius", "Radius (arcmin)", 0.0, 3600.0, 60.0, 0.5, 1, "Cone search radius"),
            f("mag", "Magnitude limit", 0.0, 30.0, 20.0, 0.1, 1, "Faintest object reported"),
            i("max", "Maximum objects", 1, 100000, 50, ""),
            text("out", "CSV output", "", false, "Written when not empty"),
            text("dir", "Data folder", "", false, "Left empty for the bundled folder"),
        ],
    },
    // The online counterpart: a TAP cone search of the same interface.
    ParamTable {
        command: "catalog_query",
        defaults: "-catalog=gaia -ra=0 -dec=0",
        params: &[
            Param {
                key: "catalog",
                label: "Catalogue",
                kind: ParamKind::Choice {
                    options: &[
                        ("gaia", "Gaia DR3 (ESA TAP)"),
                        ("gaiadr3", "Gaia DR3 (VizieR TAP)"),
                        ("apass", "APASS"),
                        ("nomad", "NOMAD"),
                        ("tycho2", "Tycho-2"),
                        ("bsc", "Bright Star Catalogue"),
                        ("simbad", "SIMBAD"),
                    ],
                    default: "gaia",
                },
                tooltip: "",
            },
            f("ra", "Right ascension (deg)", 0.0, 360.0, 0.0, 0.01, 4, "Centre of the cone"),
            f("dec", "Declination (deg)", -90.0, 90.0, 0.0, 0.01, 4, "Centre of the cone"),
            f("radius", "Radius (arcmin)", 0.001, 600.0, 30.0, 0.5, 1, "Radius of the cone"),
            f("limitmag", "Magnitude limit", 0.0, 30.0, 18.0, 0.1, 1, "Faintest star of the query"),
            i("max", "Maximum rows", 1, 100000, 3000, ""),
            text("out", "CSV output", "", false, "Written when not empty"),
        ],
    },
    // "What's in my image": the catalogue objects inside the solved field.
    ParamTable {
        command: "whats_in_my_image",
        defaults: "-catalog=all -max=500",
        params: &[
            Param {
                key: "catalog",
                label: "Catalogue",
                kind: ParamKind::Choice {
                    options: &[
                        ("all", "All catalogues"),
                        ("messier", "Messier"),
                        ("ngc", "NGC"),
                        ("ic", "IC"),
                        ("ldn", "LDN"),
                        ("sh2", "Sharpless 2"),
                        ("stars", "Named stars"),
                        ("constellations", "Constellation lines"),
                        ("celestial", "astrometric object list"),
                    ],
                    default: "all",
                },
                tooltip: "",
            },
            f("mag", "Magnitude limit", 0.0, 30.0, 20.0, 0.1, 1, "Faintest object tagged, empty for no limit"),
            i("max", "Maximum objects", 1, 100000, 500, ""),
            f("radius", "Field radius (arcmin)", 0.0, 600.0, 0.0, 1.0, 1, "Empty for the diagonal of the frame"),
            text("dir", "Data folder", "", false, "Left empty for the bundled folder"),
            text("out", "CSV output", "", false, "Written when not empty"),
        ],
    },
    // "What's in my sky": the catalogue objects above the horizon.
    ParamTable {
        command: "whats_in_my_sky",
        defaults: "-catalog=celestial -lat=45.46 -lon=9.19 -minalt=10 -mag=6",
        params: &[
            Param {
                key: "catalog",
                label: "Catalogue",
                kind: ParamKind::Choice {
                    options: &[
                        ("celestial", "astrometric object list"),
                        ("all", "All catalogues"),
                        ("messier", "Messier"),
                        ("ngc", "NGC"),
                        ("ic", "IC"),
                        ("sh2", "Sharpless 2"),
                        ("stars", "Named stars"),
                    ],
                    default: "celestial",
                },
                tooltip: "",
            },
            f("lat", "Latitude (deg)", -90.0, 90.0, 45.46, 0.01, 2, "Observer latitude, north positive"),
            f("lon", "Longitude (deg)", -180.0, 180.0, 9.19, 0.01, 2, "Observer longitude, east positive"),
            i("time", "Unix time", 0, 4_102_444_800, 0, "Empty for now"),
            f("minalt", "Minimum altitude (deg)", -90.0, 90.0, 10.0, 1.0, 1, "Objects below this altitude are not listed"),
            f("mag", "Magnitude limit", 0.0, 30.0, 6.0, 0.1, 1, "Faintest object listed"),
            i("max", "Maximum objects", 1, 100000, 200, ""),
            text("dir", "Data folder", "", false, "Left empty for the bundled folder"),
            text("out", "CSV output", "", false, "Written when not empty"),
        ],
    },
    // TStar PCCDistributionDialog: the two scatter panels of the last calibration.
    ParamTable {
        command: "pcc_distribution",
        defaults: "-dist=pcc.csv -out=pcc_distribution.svg",
        params: &[
            view("dist", "Distribution CSV", false, "Written by `pcc -dist=file.csv`"),
            text("out", "SVG output", "pcc_distribution.svg", true, ""),
        ],
    },
    // Finder chart: the catalogue overlay drawn as an SVG.
    ParamTable {
        command: "finder_chart",
        defaults: "-ra=0 -dec=0 -fov=2 -mag=12",
        params: &[
            f("ra", "Right ascension (deg)", 0.0, 360.0, 0.0, 0.01, 4, "Centre of the chart"),
            f("dec", "Declination (deg)", -90.0, 90.0, 0.0, 0.01, 4, "Centre of the chart"),
            f("fov", "Field of view (deg)", 0.001, 180.0, 2.0, 0.01, 3, "Side of the square field"),
            f("mag", "Magnitude limit", 0.0, 30.0, 12.0, 0.1, 1, "Faintest object drawn"),
            i("size", "Image size (px)", 128, 8192, 800, ""),
            Param {
                key: "catalog",
                label: "Catalogue",
                kind: ParamKind::Choice {
                    options: &[
                        ("all", "All catalogues"),
                        ("messier", "Messier"),
                        ("ngc", "NGC"),
                        ("ic", "IC"),
                        ("ldn", "LDN"),
                        ("sh2", "Sharpless 2"),
                        ("stars", "Named stars"),
                        ("celestial", "astrometric object list"),
                    ],
                    default: "all",
                },
                tooltip: "",
            },
            text("dir", "Data folder", "", false, "Left empty for the bundled folder"),
            text("out", "SVG output", "finder_chart.svg", true, ""),
        ],
    },
    ParamTable {
        command: "morphology",
        defaults: "-op=erode -size=3 -iterations=1",
        params: &[
            ichoice(
                "op",
                "Operation",
                &[(0, "Erode"), (1, "Dilate"), (2, "Open"), (3, "Close"), (4, "Gradient"), (5, "Top hat"), (6, "Black hat")],
                0,
            ),
            i("size", "Kernel size", 1, 99, 3, "Diameter of the ellipse structuring element, rounded up to an odd number"),
            i("iterations", "Iterations", 1, 32, 1, "How many times the operation is applied"),
        ],
    },
    // the engine plot dialog: the .dat file
    // the series selector
    // geometry and the output SVG.
    ParamTable {
        command: "plot",
        defaults: "-series=mean -out=plot.svg -width=800 -height=480",
        params: &[
            text("dat", "Profile file:", "", false, "A Pipeline plot .dat file (columnar series); empty plots the image"),
            Param {
                key: "series",
                label: "Series:",
                kind: ParamKind::Choice { options: &[("row", "Row"), ("col", "Column"), ("mean", "Mean diagonal")], default: "mean" },
                tooltip: "What is plotted when no .dat is given",
            },
            text("x", "X column:", "", false, "X column of the .dat file (empty: the first)"),
            text("title", "Title:", "", false, "Title of the chart"),
            i("width", "Width:", 200, 8192, 800, "SVG width in pixels"),
            i("height", "Height:", 150, 8192, 480, "SVG height in pixels"),
            text("out", "Output file:", "plot.svg", false, "The SVG file written"),
        ],
    },
    // ------------------------------------------------------------------ TStar GUI tools
    ParamTable {
        command: "aberrationremover",
        defaults: "-strength=0.5",
        params: &[f("strength", "Strength:", 0.0, 1.0, 0.5, 0.05, 2, "How far each pixel is blended toward its 5x5 median")],
    },
    ParamTable {
        command: "removepedestal",
        defaults: "-pct=0.1",
        params: &[f("pct", "Percentile:", 0.0, 50.0, 0.1, 0.1, 2, "Percentile of every channel removed as the black point")],
    },
    // The unified Perfect Palette Picker: TStar intensities
    // TStar auto stretch and target
    // the
    // eighteen the engine palettes of the verified palette engine
    // plus the engine OSC1/OSC2 frames.
    ParamTable {
        command: "perfectpalette",
        defaults: "-palette=SHO",
        params: &[
            view("ha", "Ha:", true, "Load Ha..."),
            view("oiii", "OIII:", true, "Load OIII..."),
            view("sii", "SII:", true, "Load SII..."),
            view("osc1", "OSC 1 (colour R=Ha):", true, "Load colour frame..."),
            view("osc2", "OSC 2 (colour R=SII):", true, "Load colour frame..."),
            Param {
                key: "palette",
                label: "Palette:",
                kind: ParamKind::Choice { options: FULL_PALETTES, default: "SHO" },
                tooltip: "One of the eighteen engine palettes",
            },
            f("hafactor", "Ha intensity:", 0.0, 2.0, 1.0, 0.01, 2, "Hydrogen channel multiplier before the mapping"),
            f("oiiifactor", "OIII intensity:", 0.0, 2.0, 1.0, 0.01, 2, "Oxygen channel multiplier before the mapping"),
            f("siifactor", "SII intensity:", 0.0, 2.0, 1.0, 0.01, 2, "Sulphur channel multiplier before the mapping"),
            b("stretch", "Auto stretch channels", true, "Statistical stretch of every frame to the shared target median"),
            f("target", "Target median:", 0.10, 0.50, 0.25, 0.01, 2, "Median every frame lands on after the auto stretch"),
        ],
    },
    ParamTable {
        command: "narrowbandnorm",
        defaults: "-strength=1",
        params: &[f("strength", "Strength:", 0.0, 1.0, 1.0, 0.05, 2, "How far every channel median is pulled to the shared target")],
    },
    ParamTable {
        command: "blink",
        defaults: "",
        params: &[text("files", "Frames:", "", false, "Space-separated FITS files; empty compares the frames of the working folder")],
    },
    ParamTable {
        command: "ppp",
        defaults: "-palette=SHO",
        params: &[
            text("ha", "Ha frame:", "", false, "Hydrogen-alpha narrowband frame"),
            text("oiii", "OIII frame:", "", false, "Oxygen-III narrowband frame (required)"),
            text("sii", "SII frame:", "", false, "Sulphur-II narrowband frame"),
            Param { key: "palette", label: "Palette:", kind: ParamKind::Choice { options: PALETTES, default: "SHO" }, tooltip: "" },
        ],
    },
    ParamTable {
        command: "nbtorgb",
        defaults: "-ratio=0.3 -factor=5 -saturation=1",
        params: &[
            text("ha", "Ha frame:", "", false, "Hydrogen-alpha star field"),
            text("oiii", "OIII frame:", "", false, "Oxygen-III star field"),
            text("sii", "SII frame:", "", false, "Sulphur-II star field"),
            f("ratio", "Ha:OIII ratio:", 0.0, 1.0, 0.3, 0.01, 2, "Blend of hydrogen and oxygen stars"),
            f("factor", "Stretch factor:", 0.0, 8.0, 5.0, 0.1, 2, "Star stretch amount"),
            f("saturation", "Saturation:", 0.0, 3.0, 1.0, 0.05, 2, "Star colour saturation"),
        ],
    },
    ParamTable { command: "pedestal", defaults: "", params: &[] },
    ParamTable {
        command: "sfcc",
        defaults: "-strength=1",
        params: &[f("strength", "Strength:", 0.0, 1.0, 1.0, 0.05, 2, "Share of the estimated channel-balance gains applied")],
    },
    ParamTable {
        command: "sssc",
        defaults: "-target=0.25",
        params: &[f("target", "Target median:", 0.05, 0.9, 0.25, 0.01, 3, "Median the linked statistical stretch lands on")],
    },
    ParamTable {
        command: "convo",
        defaults: "-radius=3 -kurtosis=2 -aspect=1 -rotation=0",
        params: &[
            f("radius", "Radius:", 0.1, 200.0, 5.0, 0.1, 1, "Radius of the elliptical Gaussian kernel in pixels"),
            f("kurtosis", "Kurtosis:", 0.1, 10.0, 2.0, 0.1, 2, "Exponent of the Gaussian wings"),
            f("aspect", "Aspect:", 0.1, 10.0, 1.0, 0.1, 2, "Aspect ratio of the kernel axes"),
            f("rotation", "Rotation (deg):", 0.0, 360.0, 0.0, 1.0, 1, "Orientation of the long axis"),
        ],
    },
    ParamTable {
        command: "magtool",
        defaults: "-r=6",
        params: &[
            f("x", "X:", 0.0, 100000.0, 0.0, 1.0, 1, "Column of the measured star (empty: centre of the frame)"),
            f("y", "Y:", 0.0, 100000.0, 0.0, 1.0, 1, "Row of the measured star (empty: centre of the frame)"),
            f("r", "Aperture radius:", 1.0, 50.0, 6.0, 0.5, 1, "Radius of the photometric aperture in pixels"),
        ],
    },
    ParamTable {
        command: "mosaicmaster",
        defaults: "a.fit b.fit -out=mosaic.fit",
        params: &[
            text("files", "Frames:", "", true, "Two or more plate-solved FITS frames, one per line"),
            text("out", "Output file:", "mosaic.fit", false, "The mosaic FITS written"),
        ],
    },
    // Image Peeker window: the crops of the frame, their side and the gap between them.
    ParamTable {
        command: "imagepeeker",
        defaults: "-grid=3 -panel=256 -sep=4",
        params: &[
            i("grid", "Grid:", 2, 10, 3, "Crops per row and per column of the mosaic"),
            i("panel", "Panel side (px):", 32, 1024, 256, "Side of every crop of the mosaic"),
            i("sep", "Separation (px):", 0, 64, 4, "Gap between the crops of the mosaic"),
        ],
    },
    ParamTable {
        command: "planetproj",
        defaults: "",
        params: &[
            f("cx", "Centre x (px):", 0.0, 100000.0, 0.0, 1.0, 1, "Centre of the planetary disc (empty: frame centre)"),
            f("cy", "Centre y (px):", 0.0, 100000.0, 0.0, 1.0, 1, "Centre of the planetary disc (empty: frame centre)"),
            f("r", "Radius (px):", 2.0, 100000.0, 0.0, 1.0, 1, "Radius of the disc (empty: 45 percent of the shortest side)"),
            i("width", "Width (px):", 8, 65536, 0, "Width of the unwrap (empty: 2 x radius)"),
        ],
    },
    ParamTable {
        command: "planet_wavelets",
        defaults: "-hf-size=8 -hf=10 -lf-size=12 -lf=0 -noise=3",
        params: &[
            f("offset", "Offset ADU:", 0.0, 65535.0, 0.0, 10.0, 0, "Pedestal added first, in 16-bit units"),
            f("gain", "Gain:", 0.01, 100.0, 1.0, 0.01, 2, "Multiplier of the levels after the offset"),
            f("gamma", "Gamma:", 0.05, 20.0, 1.0, 0.01, 2, "Gamma of the levels (above 1 brightens the mid tones)"),
            b("align_rgb", "Align RGB channels", true, "Align the red and the blue channel on the green one (atmospheric dispersion)"),
            f("prefilter", "Noise prefilter (px):", 0.0, 4.0, 0.0, 0.1, 1, "Smoothing of the noise before the sharpening (0: off)"),
            f("wiener", "Wiener deconvolution:", 0.0, 6.0, 0.0, 0.5, 1, "Strength of the Wiener deconvolution (0: off)"),
            f("psf", "PSF size (px):", 0.4, 5.0, 1.0, 0.05, 2, "Size of the point spread function of the deconvolution"),
            f("hf_size", "Wavelets HF size:", 1.0, 35.0, 8.0, 1.0, 0, "Scale of the fine detail the high band raises"),
            f(
                "hf",
                "Wavelets HF strength:",
                0.0,
                200.0,
                10.0,
                1.0,
                0,
                "Strength of the high band: about 10 is gentle, above 30 dark rims and ringing appear",
            ),
            f("lf_size", "Wavelets LF size:", 1.0, 25.0, 12.0, 1.0, 0, "Scale of the coarse detail the low band raises"),
            f("lf", "Wavelets LF strength:", 0.0, 60.0, 0.0, 1.0, 0, "Strength of the low band"),
            ichoice("noise_mode", "Reduce noise:", &[(0, "N1"), (1, "X1 adaptive smoothing"), (2, "X2")], 1),
            f("noise", "Noise reduction:", 0.0, 20.0, 3.0, 1.0, 0, "Amount of the noise reduction after the sharpening (0: off)"),
            f("r", "Red gain:", 0.0, 10.0, 1.0, 0.01, 3, "Gain of the red channel"),
            f("g", "Green gain:", 0.0, 10.0, 1.0, 0.01, 3, "Gain of the green channel"),
            f("b", "Blue gain:", 0.0, 10.0, 1.0, 0.01, 3, "Gain of the blue channel"),
        ],
    },
    ParamTable {
        command: "supernovahunter",
        defaults: "-ref=reference.fit -sigma=5",
        params: &[
            text("ref", "Reference frame:", "reference.fit", false, "The comparison frame the current image is measured against"),
            f("sigma", "Threshold:", 1.0, 50.0, 5.0, 0.1, 1, "Robust-sigma threshold of the difference"),
        ],
    },
    ParamTable {
        command: "exodetector",
        defaults: "-threshold=0.5 -window=5",
        params: &[
            f("threshold", "Threshold:", 0.01, 1.0, 0.5, 0.05, 2, "Depth of the dips reported as transit candidates"),
            i("window", "Window:", 1, 50, 5, "Moving window of the light-curve dip detector"),
        ],
    },
    // ------------------------------------------------------------------ the engine GUI actions
    ParamTable { command: "showtilt", defaults: "", params: &[] },
    ParamTable { command: "imageinfo", defaults: "", params: &[] },
    // Dynamic PSF of a star picked on the frame: the point, or the brightest pixel when it is
    // left empty, and the half side of the box the moments are measured in.
    ParamTable {
        command: "dynpsf",
        defaults: "",
        params: &[
            i("x", "Column:", 0, 100000, 0, "Column of the star (empty: the brightest pixel of the frame)"),
            i("y", "Row:", 0, 100000, 0, "Row of the star (empty: the brightest pixel of the frame)"),
            i("radius", "Window radius (px):", 1, 200, 7, "Half side of the box the moments are measured in"),
        ],
    },
    // Deconvolution kernel of the session: from the stars of the image (the ones picked on the
    // canvas or every suitable one), from the profile of the line, or blind.
    ParamTable {
        command: "makepsf",
        defaults: "stars",
        params: &[
            Param {
                key: "form",
                label: "Kernel from:",
                kind: ParamKind::Choice {
                    options: &[
                        ("stars", "The stars of the image"),
                        ("manual", "A profile"),
                        ("blind", "Blind estimation"),
                        ("load", "A kernel file"),
                        ("save", "Save the kernel"),
                        ("clear", "Clear the kernel"),
                    ],
                    default: "stars",
                },
                tooltip: "Where the deconvolution kernel comes from",
            },
            text("file", "Kernel file:", "", false, "File of the kernel, for the load and save forms"),
            Param {
                key: "profile",
                label: "Profile:",
                kind: ParamKind::Choice {
                    options: &[("gaussian", "Gaussian"), ("moffat", "Moffat"), ("disc", "Disc"), ("airy", "Airy")],
                    default: "gaussian",
                },
                tooltip: "Shape of the synthetic kernel",
            },
            f("fwhm", "FWHM (px):", 0.0, 100.0, 3.0, 0.05, 2, "Full width at half maximum of the profile"),
            f("angle", "Angle (deg):", -360.0, 360.0, 0.0, 1.0, 1, "Rotation of the major axis"),
            f("ratio", "Axis ratio:", 1.0, 5.0, 1.0, 0.01, 2, "Major axis over the minor one"),
            f("beta", "Moffat beta:", 0.0, 10.0, 3.0, 0.1, 2, "Beta of the Moffat profile"),
            f("dia", "Telescope diameter (mm):", 0.0, 5000.0, 0.0, 1.0, 1, "Diameter of the aperture, for the Airy disc"),
            f("fl", "Focal length (mm):", 0.0, 60000.0, 0.0, 1.0, 1, "Focal length, for the Airy disc"),
            f("wl", "Wavelength (nm):", 100.0, 30000.0, 550.0, 1.0, 0, "Wavelength of the Airy disc"),
            f("pixelsize", "Pixel size (um):", 1.0, 30.0, 1.0, 0.01, 2, "Pixel size of the sensor, for the Airy disc"),
            f("obstruct", "Central obstruction (mm):", 0.0, 100.0, 0.0, 0.1, 1, "Diameter of the central obstruction"),
            b("sym", "Symmetric kernel", false, "Use the mean FWHM on both axes"),
            i("ks", "Kernel size (px):", 1, 999, 25, "Side of the kernel (empty: the one the reference computes from the star size)"),
            text("savepsf", "Save to:", "", false, "Optional kernel file written after the build"),
            b("blind_l0", "l0 descent", true, "Blind estimation with the l0 descent estimator"),
            b("blind_si", "Spectral irregularity", false, "Blind estimation with the spectral irregularity estimator"),
            b("blind_multiscale", "Multiscale", false, "Walk the scales in the l0 estimation"),
            f("blind_lambda", "l0 weight:", 0.0, 10000.0, 1.0, 0.01, 2, "Weight of the l0 prior"),
            f("blind_comp", "Compensation:", 1.0, 10000.0, 1.0, 0.01, 2, "Compensation factor of the spectral irregularity method"),
        ],
    },
    ParamTable { command: "regframe", defaults: "", params: &[] },
    ParamTable {
        command: "ninalightcurve",
        defaults: "",
        params: &[text("out", "CSV output:", "", false, "The NINA light-curve CSV file appended or created")],
    },
    ParamTable { command: "compstars", defaults: "-max=8", params: &[i("max", "Stars:", 1, 100, 8, "Most comparison stars reported")] },
    ParamTable {
        command: "pickstar",
        defaults: "",
        params: &[
            f("x", "X:", 0.0, 100000.0, 0.0, 1.0, 1, "Column near the picked star (empty: frame centre)"),
            f("y", "Y:", 0.0, 100000.0, 0.0, 1.0, 1, "Row near the picked star (empty: frame centre)"),
        ],
    },
    ParamTable {
        command: "aligndft",
        defaults: "-ref=reference.fit",
        params: &[
            text("ref", "Reference frame:", "reference.fit", false, "The frame the current image is aligned onto"),
            f("tol", "Tolerance (px):", 1.0, 100.0, 20.0, 1.0, 0, "Largest translation searched, in pixels"),
        ],
    },
    ParamTable {
        command: "alignpsf",
        defaults: "-ref=reference.fit",
        params: &[
            text("ref", "Reference frame:", "reference.fit", false, "The frame the current image is aligned onto"),
            f("tol", "Tolerance (px):", 1.0, 100.0, 20.0, 1.0, 0, "Largest translation searched, in pixels"),
        ],
    },
    ParamTable {
        command: "alinglobal",
        defaults: "-ref=reference.fit",
        params: &[
            text("ref", "Reference frame:", "reference.fit", false, "The frame the current image is aligned onto"),
            f("tol", "Tolerance (px):", 1.0, 100.0, 20.0, 1.0, 0, "Largest translation searched, in pixels"),
        ],
    },
    ParamTable {
        command: "deconv",
        defaults: "-method=rl -psf_source=parametric -psf_radius=3 -psf_kurtosis=2 -psf_aspect=1 -psf_rotation=0 -iters=10 -sigma=2 -alpha=3000 -reg=none -gdstep=0.0003 -sb_iters=1 -wiener_alpha=500 -vc_iters=10 -relax=1 -ls_radial=0 -ls_angular=1 -ls_op=subtract",
        params: &[
            Param {
                key: "method",
                label: "Algorithm:",
                kind: ParamKind::Choice {
                    options: &[
                        ("rl", "Richardson-Lucy"),
                        ("sb", "Split Bregman"),
                        ("wiener", "Wiener"),
                        ("vancittert", "Van Cittert"),
                        ("ls", "Larson-Sekanina"),
                        ("gaussian", "Gaussian PSF (simple)"),
                    ],
                    default: "rl",
                },
                tooltip: "Deconvolution kernel applied to the image",
            },
            Param {
                key: "psf_source",
                label: "PSF Source:",
                kind: ParamKind::Choice {
                    options: &[("parametric", "Parametric PSF"), ("kernel", "PSF of the session (stars or file)")],
                    default: "parametric",
                },
                tooltip: "Build the PSF from the four rows below, or use the kernel the PSF Estimator or a loaded file left",
            },
            f("psf_radius", "PSF Radius:", 0.1, 100.0, 3.0, 0.1, 2, "Radius of the elliptical Gaussian PSF, in pixels"),
            f("psf_kurtosis", "PSF Kurtosis:", 0.1, 10.0, 2.0, 0.1, 2, "Shape exponent of the PSF profile"),
            f("psf_aspect", "PSF Aspect:", 0.1, 10.0, 1.0, 0.1, 2, "Ratio of the axes of the PSF"),
            f("psf_rotation", "PSF Rotation:", 0.0, 360.0, 0.0, 1.0, 1, "Rotation of the PSF in degrees"),
            i("iters", "Iterations:", 1, 200, 20, "Richardson-Lucy iterations"),
            f("sigma", "PSF sigma:", 0.2, 20.0, 2.0, 0.1, 2, "Radius of the Gaussian PSF estimate"),
            f(
                "alpha",
                "Regularization (alpha):",
                0.0,
                100000.0,
                3000.0,
                10.0,
                1,
                "Weight of the regularization of Richardson-Lucy and Split Bregman",
            ),
            Param {
                key: "reg",
                label: "Regularization:",
                kind: ParamKind::Choice {
                    options: &[("none", "None (Plain R-L)"), ("tv", "Total Variation (TV)"), ("fh", "Frobenius norm of the Hessian")],
                    default: "none",
                },
                tooltip: "Regularization term of the Richardson-Lucy gradient",
            },
            b("mul", "Multiplicative form", false, "Use the multiplicative update of Richardson-Lucy"),
            f("gdstep", "Gradient step:", 0.00001, 1.0, 0.0003, 0.0001, 5, "Step of the gradient descent of the additive forms"),
            i("sb_iters", "Split Bregman iterations:", 1, 100, 1, "Iterations of the Split Bregman kernel"),
            f("wiener_alpha", "Noise/Signal (alpha):", 0.0, 100000.0, 500.0, 10.0, 1, "Noise parameter of the Wiener filter"),
            i("vc_iters", "Van Cittert iterations:", 1, 1000, 10, "Iterations of the Van Cittert restoration"),
            f("relax", "Relaxation (0-1):", 0.01, 1.0, 1.0, 0.01, 2, "Relaxation of every Van Cittert step"),
            f("ls_radial", "Radial Step (px):", 0.0, 50.0, 0.0, 0.5, 1, "Radial shift of the Larson-Sekanina gradient (0: none)"),
            f("ls_angular", "Angular Step (deg):", 0.1, 360.0, 1.0, 0.5, 1, "Rotation of the Larson-Sekanina gradient"),
            Param {
                key: "ls_op",
                label: "LS Operator:",
                kind: ParamKind::Choice { options: &[("divide", "Divide"), ("subtract", "Subtract")], default: "subtract" },
                tooltip: "How the rotated copy is combined with the image",
            },
        ],
    },
    // SASPro Classical Denoise tab.
    ParamTable {
        command: "classical_denoise",
        defaults: "-method=tv",
        params: &[
            Param {
                key: "method",
                label: "Method:",
                kind: ParamKind::Choice {
                    options: &[
                        ("tv", "TV Chambolle"),
                        ("nlmeans", "Non-Local Means"),
                        ("bilateral", "Bilateral"),
                        ("gaussian", "Gaussian"),
                        ("median", "Median"),
                        ("wavelet", "Wavelet"),
                    ],
                    default: "tv",
                },
                tooltip: "The denoiser applied to the image",
            },
            b(
                "lum_only",
                "Operate on L* only (color images - preserves chroma)",
                true,
                "Run on the lightness of a Lab image and leave the chroma untouched",
            ),
            f("tv_weight", "TV Weight:", 0.0, 1.0, 0.1, 0.01, 2, "Weight of the total variation term"),
            i("tv_iter", "Max Iterations:", 1, 100, 10, "Iterations of the projection algorithm"),
            f("nlm_h", "h (strength):", 0.001, 0.3, 0.015, 0.001, 3, "Cut-off distance: the strength of the denoising"),
            i("nlm_patch", "Patch size:", 3, 15, 5, "Patch size in pixels (odd)"),
            i("nlm_dist", "Search dist:", 3, 21, 7, "Search distance in pixels (odd)"),
            i("bil_d", "Diameter:", 1, 25, 9, "Diameter of the neighbourhood of each pixel"),
            f("bil_sigma_color", "Sigma colour:", 1.0, 200.0, 50.0, 1.0, 0, "Sigma in colour space"),
            f("bil_sigma_space", "Sigma space:", 1.0, 200.0, 50.0, 1.0, 0, "Sigma in coordinate space"),
            f("gau_sigma", "Sigma:", 0.1, 10.0, 1.0, 0.1, 1, "Sigma of the Gaussian filter in pixels"),
            i("med_size", "Kernel size:", 1, 15, 3, "Size of the median window (odd)"),
            f("wav_sigma", "Noise σ (0=auto):", 0.0, 0.3, 0.0, 0.001, 3, "Noise of the image; 0 estimates it"),
            Param {
                key: "wav_wavelet",
                label: "Wavelet:",
                kind: ParamKind::Choice {
                    options: &[
                        ("db1", "db1"),
                        ("db2", "db2"),
                        ("db4", "db4"),
                        ("db8", "db8"),
                        ("sym4", "sym4"),
                        ("sym8", "sym8"),
                        ("coif1", "coif1"),
                        ("bior1.3", "bior1.3"),
                    ],
                    default: "db2",
                },
                tooltip: "Wavelet family of the shrinkage",
            },
            Param {
                key: "wav_mode",
                label: "Threshold mode:",
                kind: ParamKind::Choice { options: &[("soft", "soft"), ("hard", "hard")], default: "soft" },
                tooltip: "Soft is smoother, hard keeps sharper edges and may ring",
            },
        ],
    },
    ParamTable {
        command: "payne",
        defaults: "-d=3 -b=2 -sp=0.5",
        params: &[
            f("d", "Stretch (D):", 0.0, 10.0, 3.0, 0.1, 2, "Strength of the hyperbolic stretch"),
            f("b", "Local intensity (B):", -5.0, 15.0, 2.0, 0.1, 2, "Focus of the stretch around the symmetry point"),
            f("sp", "Symmetry point (SP):", 0.0, 1.0, 0.5, 0.001, 3, "Level around which the stretch is centred"),
        ],
    },
    ParamTable {
        command: "icctool",
        defaults: "-profile=srgb -intent=perceptual -action=convert",
        params: &[
            Param {
                key: "action",
                label: "Action",
                kind: ParamKind::Choice {
                    options: &[
                        ("assign", "Assign Profile (keep pixel values, change interpretation)"),
                        ("convert", "Convert to Profile (change pixel values to match visual intent)"),
                    ],
                    default: "convert",
                },
                tooltip: "Assign only changes how the colours are read; convert rewrites the pixel values",
            },
            Param {
                key: "profile",
                label: "Profile:",
                kind: ParamKind::Choice {
                    options: &[
                        ("srgb", "sRGB IEC61966-2.1"),
                        ("adobergb", "Adobe RGB (1998)"),
                        ("prophoto", "ProPhoto RGB"),
                        ("linear", "Linear RGB"),
                        ("custom", "Custom ICC Profile..."),
                    ],
                    default: "srgb",
                },
                tooltip: "The destination profile",
            },
            Param {
                key: "file",
                label: "ICC File:",
                kind: ParamKind::Path { optional: true },
                tooltip: "The ICC file of the custom profile",
            },
            text("intent", "Rendering intent:", "perceptual", false, "perceptual, relative, saturation or absolute"),
        ],
    },
    ParamTable {
        command: "wavelets",
        defaults: "-layers=3 -strength=1",
        params: &[
            i("layers", "Layers:", 2, 6, 3, "Wavelet planes of the decomposition"),
            f("strength", "Detail strength:", 0.0, 3.0, 1.0, 0.05, 2, "Multiplier of the detail planes at reconstruction"),
        ],
    },
    ParamTable {
        command: "linearmatch",
        defaults: "-ref=reference.fit",
        params: &[text("ref", "Reference frame:", "reference.fit", false, "The frame every channel is matched to")],
    },
    // ------------------------------------------------------------------ Extended stacking front-ends
    // The extended stack forms collect the full option surface of the `stack` engine
    // (the forms and the console share the same words, built by stack_line_from_form).
    ParamTable {
        command: "register",
        defaults: "seq_ ",
        params: &[
            text("sequence", "Sequence:", "", false, "Name of the sequence to register"),
            Param {
                key: "transf",
                label: "Transformation:",
                kind: ParamKind::Choice {
                    options: &[("shift", "Shift"), ("similarity", "Similarity"), ("affine", "Affine"), ("homography", "Homography")],
                    default: "homography",
                },
                tooltip: "Registration model (RegistrationDialog's matching: shifts or free transforms)",
            },
            b("twopass", "Two-pass registration", false, "Run the registration twice with the second pass on the first result (-2pass)"),
            b("selected", "Selected frames only", false, "Register only the selected images of the sequence (-selected)"),
            b("nostarlist", "Minimal memory (no star lists)", false, "Save RAM at the cost of sequencing time (-nostarlist)"),
            b("noclamp", "No interpolation clamping", false, "Keep the full interpolation result for cubic/Lanczos4 (-noclamp)"),
            Param {
                key: "layer",
                label: "Layer:",
                kind: ParamKind::Choice {
                    options: &[("auto", "Auto (green/luminance)"), ("0", "Red"), ("1", "Green"), ("2", "Blue")],
                    default: "auto",
                },
                tooltip: "Colour layer used for alignment (-layer=)",
            },
            text("prefix", "Output prefix:", "", false, "Prefix of the registered sequence (-prefix=)"),
            i("minpairs", "Min star pairs:", 4, 500, 10, "Minimum common stars for a usable solution (-minpairs=)"),
            i("maxstars", "Max stars:", 100, 2000, 500, "Star detection ceiling per frame (-maxstars=)"),
            Param {
                key: "interp",
                label: "Interpolation:",
                kind: ParamKind::Choice {
                    options: &[
                        ("nearest", "Nearest"),
                        ("linear", "Bilinear"),
                        ("cubic", "Bicubic"),
                        ("area", "Pixel area"),
                        ("lanczos4", "Lanczos-4"),
                        ("none", "None (pixel shifts)"),
                    ],
                    default: "lanczos4",
                },
                tooltip: "Resampling interpolation (-interp=)",
            },
            f("scale", "Scale:", 0.1, 3.0, 1.0, 0.01, 2, "Resampling scale factor (-scale=; 1 keeps the geometry)"),
            b("drizzle", "Drizzle data", false, "Store the drizzle data with the registration (-drizzle)"),
            f("pixfrac", "Drizzle pixfrac:", 0.0, 2.0, 1.0, 0.05, 2, "Pixel fraction of the drizzle integration (-pixfrac=)"),
            Param {
                key: "kernel",
                label: "Drizzle kernel:",
                kind: ParamKind::Choice {
                    options: &[
                        ("square", "Square"),
                        ("point", "Point"),
                        ("turbo", "Turbo"),
                        ("gaussian", "Gaussian"),
                        ("lanczos2", "Lanczos-2"),
                        ("lanczos3", "Lanczos-3"),
                    ],
                    default: "square",
                },
                tooltip: "Kernel of the drizzle integration (-kernel=)",
            },
            text("flat", "Flat frame:", "", false, "Flat applied during drizzle (-flat=)"),
            Param {
                key: "disto",
                label: "Distortion:",
                kind: ParamKind::Choice {
                    options: &[
                        ("none", "None"),
                        ("image", "From the current image"),
                        ("file", "From a FITS file"),
                        ("master", "From the master distortion map"),
                    ],
                    default: "none",
                },
                tooltip: "Distortion correction source (-disto=)",
            },
            text("disto_file", "Distortion file:", "", false, "FITS holding the distortion map when Distortion is From file"),
            text("extref", "External reference:", "", false, "Reference FITS outside the sequence (-extref=)"),
        ],
    },
    ParamTable {
        command: "stackextended",
        defaults: "light_ -reject=sigma -feather=0",
        params: &[
            text("sequence", "Sequence:", "", false, "Name of the sequence to stack"),
            Param {
                key: "method",
                label: "Method:",
                kind: ParamKind::Choice {
                    options: &[("mean", "Mean (rejection)"), ("med", "Median"), ("sum", "Sum"), ("max", "Maximum"), ("min", "Minimum")],
                    default: "mean",
                },
                tooltip: "Pixel combination mode of the integration",
            },
            Param {
                key: "rejection",
                label: "Rejection:",
                kind: ParamKind::Choice { options: &[("sigma", "Sigma clipping"), ("none", "No rejection")], default: "sigma" },
                tooltip: "Pixel rejection of the integration (`stack rej` on/off)",
            },
            Param {
                key: "rejtype",
                label: "Rejection variant:",
                kind: ParamKind::Choice {
                    options: &[
                        ("w", "Winsorized sigma"),
                        ("s", "Linear sigma"),
                        ("p", "Percentile"),
                        ("a", "Average sigma"),
                        ("m", "Median sigma"),
                        ("l", "Linear fit"),
                        ("g", "Generalized ESD"),
                        ("n", "None"),
                    ],
                    default: "w",
                },
                tooltip: "Rejection algorithm variant (engine rej type)",
            },
            f("siglo", "Sigma low:", 0.0, 10.0, 3.0, 0.1, 2, "Lower rejection threshold in sigmas"),
            f("sighi", "Sigma high:", 0.0, 10.0, 3.0, 0.1, 2, "Upper rejection threshold in sigmas"),
            Param {
                key: "norm",
                label: "Normalization:",
                kind: ParamKind::Choice {
                    options: &[
                        ("none", "None"),
                        ("add", "Additive"),
                        ("mul", "Multiplicative"),
                        ("addscale", "Additive + scaling"),
                        ("mulscale", "Multiplicative + scaling"),
                    ],
                    default: "addscale",
                },
                tooltip: "Input normalisation of the integration (-norm=)",
            },
            Param {
                key: "weight",
                label: "Weighting:",
                kind: ParamKind::Choice {
                    options: &[
                        ("", "None"),
                        ("noise", "Noise"),
                        ("nbstars", "Star count"),
                        ("wfwhm", "FWHM"),
                        ("roundness", "Roundness"),
                        ("quality", "Quality"),
                        ("nbstack", "Stack count"),
                    ],
                    default: "noise",
                },
                tooltip: "Per-image weighting (-weight=)",
            },
            b("fastnorm", "Fast normalization", false, "Additive normalization on random subsamples (-fastnorm)"),
            b("output_norm", "Normalize output to [0,1]", true, "Renormalize the stacked result (-output_norm)"),
            b("rgb_equal", "Equalize RGB channels", false, "Channel equalization of mean colour stacking (-rgb_equal)"),
            b(
                "rejmaps",
                "Create rejection maps",
                false,
                "Low/high rejection map FITS next to the result (-rejmaps, with the AstroT combined map)",
            ),
            b("overlap_norm", "Normalize on overlaps", false, "Overlap statistics for weighted mean stacks (-overlap_norm)"),
            f("feather", "Feather (px):", 0.0, 2000.0, 0.0, 1.0, 0, "Edge blending of the stacked frame in pixels (-feather=)"),
            b("maximize", "Maximize framing", false, "Keep every pixel of every registered frame (-maximize)"),
            b("upscale", "Upscale output", false, "Double the integration resolution (-upscale)"),
            b(
                "bit16",
                "16-bit output",
                false,
                "Write a 16-bit FITS instead of 32-bit floats (-16b is the AstroT form of the engine's default)",
            ),
            b("filter_incl", "Selected images only", false, "Stack only the selected images (-filter-incl)"),
            text("out", "Output file:", "", false, "The stacked FITS written (empty: the sequence name)"),
        ],
    },
    ParamTable {
        command: "stackall_multi",
        defaults: "-reject=sigma",
        params: &[
            Param {
                key: "method",
                label: "Method:",
                kind: ParamKind::Choice {
                    options: &[("mean", "Mean (rejection)"), ("med", "Median"), ("sum", "Sum"), ("max", "Maximum"), ("min", "Minimum")],
                    default: "mean",
                },
                tooltip: "Pixel combination mode of every integration",
            },
            Param {
                key: "rejection",
                label: "Rejection:",
                kind: ParamKind::Choice { options: &[("sigma", "Sigma clipping"), ("none", "No rejection")], default: "sigma" },
                tooltip: "Pixel rejection of every integration of the working directory",
            },
            Param {
                key: "rejtype",
                label: "Rejection variant:",
                kind: ParamKind::Choice {
                    options: &[
                        ("w", "Winsorized sigma"),
                        ("s", "Linear sigma"),
                        ("p", "Percentile"),
                        ("a", "Average sigma"),
                        ("m", "Median sigma"),
                        ("l", "Linear fit"),
                        ("g", "Generalized ESD"),
                        ("n", "None"),
                    ],
                    default: "w",
                },
                tooltip: "Rejection algorithm variant (engine rej type)",
            },
            f("siglo", "Sigma low:", 0.0, 10.0, 3.0, 0.1, 2, "Lower rejection threshold in sigmas"),
            f("sighi", "Sigma high:", 0.0, 10.0, 3.0, 0.1, 2, "Upper rejection threshold in sigmas"),
            Param {
                key: "norm",
                label: "Normalization:",
                kind: ParamKind::Choice {
                    options: &[
                        ("none", "None"),
                        ("add", "Additive"),
                        ("mul", "Multiplicative"),
                        ("addscale", "Additive + scaling"),
                        ("mulscale", "Multiplicative + scaling"),
                    ],
                    default: "addscale",
                },
                tooltip: "Input normalisation of every integration (-norm=)",
            },
            Param {
                key: "weight",
                label: "Weighting:",
                kind: ParamKind::Choice {
                    options: &[
                        ("", "None"),
                        ("noise", "Noise"),
                        ("nbstars", "Star count"),
                        ("wfwhm", "FWHM"),
                        ("roundness", "Roundness"),
                        ("quality", "Quality"),
                        ("nbstack", "Stack count"),
                    ],
                    default: "noise",
                },
                tooltip: "Per-image weighting (-weight=)",
            },
            b("fastnorm", "Fast normalization", false, "Additive normalization on random subsamples (-fastnorm)"),
            b("output_norm", "Normalize output to [0,1]", true, "Renormalize the stacked results (-output_norm)"),
            b("rgb_equal", "Equalize RGB channels", false, "Channel equalization of mean colour stacking (-rgb_equal)"),
            b("rejmaps", "Create rejection maps", false, "Low/high rejection maps next to every result (-rejmaps)"),
            b("overlap_norm", "Normalize on overlaps", false, "Overlap statistics for weighted mean stacks (-overlap_norm)"),
            f("feather", "Feather (px):", 0.0, 2000.0, 0.0, 1.0, 0, "Edge blending in pixels (-feather=)"),
            b("maximize", "Maximize framing", false, "Keep every pixel of every registered frame (-maximize)"),
            b("bit16", "16-bit output", false, "Write 16-bit FITS results (-16b)"),
            b("filter_incl", "Selected images only", false, "Stack only the selected images (-filter-incl)"),
        ],
    },
    ParamTable {
        command: "alignkombat",
        defaults: "light_ -trans=shift",
        params: &[
            text("sequence", "Sequence:", "", false, "Name of the sequence to register and stack"),
            Param {
                key: "trans",
                label: "Transformation:",
                kind: ParamKind::Choice {
                    options: &[("shift", "Shift"), ("similarity", "Similarity"), ("affine", "Affine"), ("homography", "Homography")],
                    default: "shift",
                },
                tooltip: "Registration model applied to the sequence",
            },
            b("twopass", "Two-pass registration", false, "Run the registration twice with the second pass on the first result"),
        ],
    },
    ParamTable {
        command: "planetarystacker",
        defaults: "seq_ -keep=20",
        params: &[
            text("sequence", "Sequence:", "", false, "Name of the planetary sequence"),
            path("out", "Output file:", true, "The stacked FITS written (empty: the sequence name)"),
            Param {
                key: "align",
                label: "Alignment:",
                kind: ParamKind::Choice { options: &[("planet", "Planet"), ("surface", "Surface")], default: "planet" },
                tooltip: "Small object on dark sky, or a filled surface (Moon, Sun)",
            },
            Param {
                key: "engine",
                label: "Engine:",
                kind: ParamKind::Choice { options: &[("lucky", "Lucky"), ("warp", "Warp"), ("patch", "Patch")], default: "lucky" },
                tooltip: "How the aligned frames are warped onto the reference",
            },
            Param {
                key: "debayer",
                label: "Debayer:",
                kind: ParamKind::Choice {
                    options: &[
                        ("none", "None (single plane)"),
                        ("bilinear", "Bilinear"),
                        ("vng", "VNG"),
                        ("ahd", "AHD"),
                        ("amaze", "AMaZE"),
                        ("dcb", "DCB"),
                        ("hphd", "HPHD"),
                        ("igv", "IGV"),
                        ("lmmse", "LMMSE"),
                        ("rcd", "RCD"),
                    ],
                    default: "lmmse",
                },
                tooltip: "Demosaicing of the colour frames of the stack",
            },
            i("keep", "Frames kept:", 1, 100, 50, "Percentage of the best frames that enter the stack"),
            i("stack_frames", "Frames:", -1, 100000, -1, "Exact count of frames that enter the stack (negative: use the percentage)"),
            i("ap_step", "Alignment point step:", 0, 400, 0, "Distance of the alignment points, in pixels (0: automatic)"),
            i("half_box", "Half box:", 4, 200, 24, "Half width of the alignment points, in pixels"),
            i("search_width", "Search width:", 1, 200, 14, "How far every alignment point is searched, in pixels"),
            i("search_global", "Global search:", 0, 400, 34, "Width of the search of the whole frame, in pixels"),
            f("min_structure", "Minimum structure:", 0.0, 1.0, 0.04, 0.01, 3, "Structure below which an alignment point is dropped"),
            i("min_brightness", "Minimum brightness:", 0, 65535, 10, "Brightness below which an alignment point is dropped"),
            i("min_contrast", "Minimum contrast:", 0, 65535, 0, "Contrast below which an alignment point is dropped (0: no bound)"),
            f("shift_smooth", "Shift smoothing:", 0.0, 20.0, 2.5, 0.1, 1, "Radius of the smoothing of the local shifts (0: no smoothing)"),
            b("skip_failed_aps", "Skip failed points", false, "Leave out the alignment points that could not be placed"),
            b("no_normalize", "No frame normalization", false, "Stack the frames without normalising their brightness"),
            b("out_32b", "32-bit output", false, "Write the stack as 32-bit floats"),
            b("derot", "Derotate the disc", false, "Turn every frame back to the orientation of the first one"),
            i("derot_r", "Disc radius:", 0, 100000, 0, "Radius of the disc in pixels (0: 0.45 of the short side)"),
            i("derot_cx", "Disc centre X:", 0, 100000, 0, "Centre of the disc along x (0: the centre of the frame)"),
            i("derot_cy", "Disc centre Y:", 0, 100000, 0, "Centre of the disc along y (0: the centre of the frame)"),
            f("derot_pole", "Spin axis angle:", -180.0, 180.0, 0.0, 1.0, 1, "Position angle of the spin axis, in degrees"),
            f("derot_sublat", "Sub-observer latitude:", -90.0, 90.0, 0.0, 1.0, 1, "Tilt of the pole towards the viewer, in degrees"),
            f(
                "derot_step",
                "Longitude per frame:",
                -90.0,
                90.0,
                0.0,
                0.01,
                4,
                "Longitude the frames show from one frame to the next, in degrees",
            ),
            f(
                "derot_period",
                "Rotation period:",
                0.0,
                1000.0,
                0.0,
                0.01,
                3,
                "Rotation period of the body in hours (0: use the longitude per frame)",
            ),
            f("derot_interval", "Frame interval:", 0.0, 3600.0, 0.0, 0.01, 3, "Seconds between two frames, with the rotation period"),
        ],
    },
    ParamTable {
        command: "surfacemosaic",
        defaults: "a.fit b.fit -out=mosaic.fit",
        params: &[
            text("files", "Frames:", "", true, "Two or more plate-solved FITS frames, one per line"),
            text("out", "Output file:", "mosaic.fit", false, "The mosaic FITS written"),
        ],
    },
    ParamTable {
        command: "stackingsuite",
        defaults: "seq_ -mode=deepsky",
        params: &[
            text("sequence", "Sequence:", "", false, "Name of the sequence to register and stack"),
            Param {
                key: "mode",
                label: "Mode:",
                kind: ParamKind::Choice {
                    options: &[("deepsky", "Deep Sky"), ("planetary", "Planetary"), ("lunar", "Lunar")],
                    default: "deepsky",
                },
                tooltip: "Data class the engine settings are tuned for",
            },
            text("out", "Output file:", "", false, "The stacked FITS written (empty: the sequence name)"),
        ],
    },
    ParamTable {
        command: "background",
        defaults: "-method=median -radius=32",
        params: &[
            Param {
                key: "method",
                label: "Method:",
                kind: ParamKind::Choice {
                    options: &[("median", "Median estimate"), ("polynomial", "Polynomial of degree 2")],
                    default: "median",
                },
                tooltip: "Model of the extracted background",
            },
            f("radius", "Radius:", 8.0, 512.0, 32.0, 1.0, 0, "Radius of the background estimation window"),
        ],
    },
    // TStar ABEDialog: the form of the dialog, at the values it opens on. The exclusion polygons
    // are drawn on the image (`exclude`).
    ParamTable {
        command: "abe",
        defaults: "-degree=2 -samples=100 -down=4 -patch=15 -rbf=1 -smooth=1 -normalize=1",
        params: &[
            i("degree", "Degree:", 0, 6, 2, "Degree of the polynomial surface, 0 for none"),
            i("samples", "Samples:", 10, 10000, 100, "Background samples of the grid"),
            i("down", "Downsample:", 1, 16, 4, "Box factor of the image the model is fitted on"),
            i("patch", "Patch Size:", 5, 151, 15, "Side of the median box of a sample"),
            b("rbf", "Enable RBF", true, "Fit a radial model to what the polynomial leaves"),
            f("smooth", "RBF Smooth:", 0.01, 10.0, 1.0, 0.1, 2, "Regularisation of the radial model"),
            b(
                "normalize",
                "Normalize Background (Undo Color Calib)",
                true,
                "If checked, aligns channel backgrounds to the same level.\nUncheck if you have already performed Photometric Color Calibration (PCC).",
            ),
            b("show_bg", "Result = Background Model", false, "The image is replaced by the background model"),
        ],
    },
    ParamTable {
        command: "exportfits",
        defaults: "-file=export.fits -format=f32",
        params: &[
            text("file", "File:", "export.fits", false, "The FITS file written"),
            Param {
                key: "format",
                label: "Sample format:",
                kind: ParamKind::Choice {
                    options: &[("u8", "8-bit unsigned"), ("u16", "16-bit unsigned"), ("f32", "32-bit float"), ("f64", "64-bit float")],
                    default: "f32",
                },
                tooltip: "BITPIX of the written FITS",
            },
        ],
    },
    ParamTable {
        command: "whitebalance",
        defaults: "",
        params: &[
            f("r", "Red gain:", 0.0, 4.0, 1.0, 0.01, 2, "Manual gain of the red channel"),
            f("g", "Green gain:", 0.0, 4.0, 1.0, 0.01, 2, "Manual gain of the green channel"),
            f("b", "Blue gain:", 0.0, 4.0, 1.0, 0.01, 2, "Manual gain of the blue channel"),
            b("auto", "Auto from image content", true, "Estimate the gains from the image; the manual gains are ignored"),
        ],
    },
    ParamTable {
        command: "helpbrowser",
        defaults: "",
        params: &[text("topic", "Topic:", "", false, "Only commands whose name or summary contains it are listed")],
    },
    // ------------------------------------------------------------------ the engine background extraction (subsky)
    // Background extraction: the model of the command, the sample grid or the automatic model,
    // and the samples picked on the canvas (which the window hands over as `samples_at`).
    ParamTable {
        command: "subsky",
        defaults: "3 -samples=20 -tolerance=1.0",
        params: &[
            Param {
                key: "method",
                label: "Model:",
                kind: ParamKind::Choice {
                    options: &[("poly", "Polynomial"), ("rbf", "Thin-plate spline (RBF)"), ("auto", "Automatic (sample free)")],
                    default: "poly",
                },
                tooltip: "Polynomial of degree 1 to 4, thin-plate spline, or the sample-free automatic model",
            },
            i("degree", "Polynomial degree:", 1, 4, 3, "Degree of the polynomial model"),
            i("samples", "Samples per row:", 2, 1000, 20, "Columns of the automatic grid of samples"),
            f(
                "tolerance",
                "Sample tolerance:",
                0.0,
                50.0,
                1.0,
                0.1,
                2,
                "How far above the median a sample may be before it is dropped (0 keeps every sample)",
            ),
            f("smooth", "Spline smoothness:", 0.0, 1.0, 0.5, 0.01, 2, "Smoothing of the thin-plate spline"),
            b("existing", "Keep the existing samples", false, "Use the samples already picked instead of generating a grid"),
            f("scale", "Model scale:", 1.0, 10.0, 5.0, 0.1, 1, "Relative scale of the automatic model, higher is smoother"),
            f("smoothness", "Model smoothness:", 0.0, 10.0, 1.0, 0.1, 1, "Extra regularisation of the automatic model"),
            b("protect", "Protect structures", true, "Keep the objects brighter than the model out of it"),
            f(
                "protect_threshold",
                "Protection threshold:",
                0.0,
                1.0,
                0.05,
                0.005,
                3,
                "Brightness above the model that is treated as a structure",
            ),
            f("protect_amount", "Protection growth:", 0.0, 1.0, 0.5, 0.01, 2, "How far the protection mask grows"),
            b("simplified", "Stiff polynomial first", false, "Fit a polynomial first and remove it, then the multiscale model"),
            i("auto_degree", "Polynomial degree (automatic):", 1, 6, 1, "Degree of the polynomial of the automatic model"),
            Param {
                key: "downsample",
                label: "Working scale:",
                kind: ParamKind::IntChoice { options: &[(1, "Full"), (2, "Half"), (4, "Quarter"), (8, "Eighth")], default: 4 },
                tooltip: "Internal working scale of the automatic model",
            },
            Param {
                key: "mode",
                label: "Correction:",
                kind: ParamKind::Choice {
                    options: &[("subtract", "Subtract the model"), ("divide", "Divide by the model")],
                    default: "subtract",
                },
                tooltip: "How the automatic model is applied to the image",
            },
            b("dither", "Dither", false, "Dither the result, as the reference does on a sequence"),
        ],
    },
    ParamTable {
        command: "wavescale_dark_enhance",
        defaults: "-scales=6 -boost=5 -mask_gamma=1 -iterations=2",
        params: &[
            i("scales", "Scales:", 2, 8, 6, "Wavelet scales of the dark structure enhance"),
            f("boost", "Boost:", 0.0, 20.0, 5.0, 0.1, 1, "Strength of the dark-region detail boost"),
            f("mask_gamma", "Mask Gamma:", 0.1, 5.0, 1.0, 0.05, 2, "Gamma of the darkness mask"),
            i("iterations", "Iterations:", 1, 8, 2, "Mask and enhancement recomputation passes"),
            path("mask", "External mask:", true, "A mono frame of the same size that replaces the darkness mask"),
        ],
    },
    ParamTable {
        command: "linear_fit",
        defaults: "-channel=highest -rescale=clip",
        params: &[
            Param {
                key: "channel",
                label: "Reference channel:",
                kind: ParamKind::IntChoice {
                    options: &[(0, "Brightest channel"), (1, "Faintest channel"), (2, "Red"), (3, "Green"), (4, "Blue")],
                    default: 0,
                },
                tooltip: "Channel the fit uses as the reference",
            },
            Param {
                key: "rescale",
                label: "Rescale:",
                kind: ParamKind::IntChoice { options: &[(0, "Clip to [0, 1]"), (1, "Normalize"), (2, "No rescale")], default: 0 },
                tooltip: "Post-fit best-fit normalization",
            },
            text("ref", "Reference file:", "", false, "The frame every channel is fitted to; empty for the internal channel"),
        ],
    },
    ParamTable {
        command: "epf",
        defaults: "-guided -d=5 -si=11 -ss=11 -mod=1",
        params: &[
            b("guided", "Guided filter", true, "Follow the edges of the image itself (guided filter) instead of the bilateral filter"),
            f("d", "Diameter", 0.0, 20.0, 5.0, 1.0, 1, "Diameter of the filter, three times the radius of the guided one"),
            f(
                "sigma_col",
                "Sigma (colour)",
                0.001,
                65535.0,
                11.0,
                1.0,
                2,
                "Intensity sigma: the difference in pixel values the filter acts strongly upon",
            ),
            f(
                "sigma_space",
                "Sigma (spatial)",
                0.001,
                32.0,
                11.0,
                1.0,
                2,
                "Spatial sigma, where the diameter comes from when the guided filter is asked for one",
            ),
            f(
                "modulation",
                "Modulation",
                0.01,
                1.0,
                1.0,
                0.05,
                2,
                "Strength of the effect: one is the whole filter, less mixes the original back in",
            ),
        ],
    },
    ParamTable {
        command: "supernova_scan",
        defaults: "-threshold=0.1",
        params: &[
            text("ref_image", "Reference image (file)", "", false, "Reference frame the search images are compared against"),
            text(
                "search",
                "Search images (comma separated)",
                "",
                true,
                "One or more files the hunter searches for transient or moving anomalies",
            ),
            f(
                "threshold",
                "Threshold",
                0.0,
                10.0,
                0.1,
                0.01,
                4,
                "Minimum positive difference after the hunter stretch (reference default 0.1)",
            ),
            b("cosmetic", "Cosmetic correction", false, "Apply the cosmetic correction (sigmas 5.0, 5.0, 5.0) to the search frames first"),
        ],
    },
    // TStar CurvesDialog: the control points of the spline (a row of x,y pairs edited as text,
    // as in the code editor of the reference) and the channels the curve is applied to. The
    // channels choice lists the letter sets TStar's three check boxes can produce.
    ParamTable {
        command: "curves",
        defaults: "-points=0,0,0.25,0.25,0.75,0.75,1,1 -channels=rgb -interp=spline",
        params: &[
            text(
                "points",
                "Control points (x,y pairs):",
                "0,0,0.25,0.25,0.75,0.75,1,1",
                true,
                "The spline knots of the curve, between 0 and 1; at least two pairs",
            ),
            Param {
                key: "channels",
                label: "Channels:",
                kind: ParamKind::Choice {
                    options: &[
                        ("rgb", "Red, Green and Blue"),
                        ("r", "Red only"),
                        ("g", "Green only"),
                        ("b", "Blue only"),
                        ("rg", "Red and Green"),
                        ("rb", "Red and Blue"),
                        ("gb", "Green and Blue"),
                        ("l", "L* (lightness)"),
                        ("c", "Chroma"),
                        ("rgl", "Red, Green and L*"),
                        ("rgbl", "Red, Green, Blue and L*"),
                        ("rgbc", "Red, Green, Blue and chroma"),
                    ],
                    default: "rgb",
                },
                tooltip: "The channels the curve is applied to; l is the L* of CIELAB, c the chroma",
            },
            Param {
                key: "interp",
                label: "Interpolation:",
                kind: ParamKind::Choice { options: &[("spline", "Natural cubic spline"), ("akima", "Akima (local)")], default: "spline" },
                tooltip: "How the curve is drawn between its control points",
            },
        ],
    },
    // The RGB composition: the three mono frames picked in the file rows of the window and the
    // composed result. The same window edits the layered form (up to eight tinted, weighted and
    // shifted frames) and starts the composition from there.
    ParamTable {
        command: "rgbcomp",
        defaults: "red.fit green.fit blue.fit -out=rgb.fit",
        params: &[
            path("red", "Red:", false, "The mono frame of the red channel"),
            path("green", "Green:", false, "The mono frame of the green channel"),
            path("blue", "Blue:", false, "The mono frame of the blue channel"),
            path("out", "Output file:", false, "The composed RGB image written (empty: composed_rgb)"),
        ],
    },
    // TStar ConversionDialog: the output list of the engine's `convert` and `convertraw`. The dialog
    // writes a sequence of converted frames
    // so the parameters are the output sequence
    // its
    // directory and the frame container.
    ParamTable {
        command: "convert",
        defaults: "converted -start=1 -out=converted",
        params: &[
            text("name", "Output sequence:", "converted", false, "Name of the sequence written"),
            i("start", "First index:", 1, 65535, 1, "Index of the first frame of the sequence"),
            text("out", "Output directory:", "converted", false, "Directory the converted frames are written to"),
            b("debayer", "Debayer the frames", false, "Demosaic every converted frame with the session settings"),
            b("fitseq", "FITS sequence container", false, "Write one FITSEQ file instead of one FITS per frame"),
            b("ser", "SER container", false, "Write one SER file instead of one FITS per frame"),
        ],
    },
    ParamTable {
        command: "convertraw",
        defaults: "converted -start=1 -out=converted",
        params: &[
            text("name", "Output sequence:", "converted", false, "Name of the sequence written"),
            i("start", "First index:", 1, 65535, 1, "Index of the first frame of the sequence"),
            text("out", "Output directory:", "converted", false, "Directory the converted frames are written to"),
            b("debayer", "Debayer the frames", false, "Demosaic every converted RAW frame"),
            Param {
                key: "wb",
                label: "White balance:",
                kind: ParamKind::Choice { options: &[("none", "None"), ("camera", "As shot (camera)")], default: "none" },
                tooltip: "Scale the debayered channels by the white balance the RAW header carries (needs Debayer)",
            },
            Param {
                key: "black",
                label: "Black level:",
                kind: ParamKind::Choice { options: &[("camera", "Camera"), ("none", "None")], default: "camera" },
                tooltip: "Subtract the black level of the sensor, or keep the raw offsets",
            },
            b("fix_xtrans", "Fix X-Trans AF pixels", false, "Repair the auto-focus pixels of a Fuji X-Trans frame before the demosaicing"),
            b("fitseq", "FITS sequence container", false, "Write one FITSEQ file instead of one FITS per frame"),
            b("ser", "SER container", false, "Write one SER file instead of one FITS per frame"),
        ],
    },
    ParamTable {
        command: "convertall",
        defaults: "*.fit -out=converted",
        params: &[
            text("pattern", "File pattern:", "*.fit", false, "Prefix or wildcard of the files converted"),
            text("out", "Output directory:", "converted", false, "Directory the converted frames are written to"),
        ],
    },
    // the engine `show` (TStar's annotation overlay): the catalogue file
    // a single object
    // or the
    // clearing of the overlay.
    ParamTable {
        command: "show",
        defaults: "M42 83.822 -5.391",
        params: &[
            Param {
                key: "mode",
                label: "Overlay:",
                kind: ParamKind::Choice {
                    options: &[("object", "One object"), ("list", "Catalogue file"), ("clear", "Clear the overlay")],
                    default: "object",
                },
                tooltip: "What the overlay is drawn from",
            },
            text("name", "Object name:", "M42", false, "Label of the object drawn, or the name given to a pair of coordinates"),
            f("ra", "Right ascension (deg):", 0.0, 360.0, 83.822, 0.001, 4, "Right ascension of the object, in degrees"),
            f("dec", "Declination (deg):", -90.0, 90.0, -5.391, 0.001, 4, "Declination of the object, in degrees"),
            text("file", "Catalogue CSV:", "", false, "Catalogue file with ra,dec columns (used by the catalogue mode)"),
            b("log", "Log the objects", true, "Print the objects found in the image"),
            b("tag", "Draw the tags", true, "Write the name of every object next to it"),
        ],
    },
    // the engine `denoise` (TStar denoise panel): the NL-Bayes modulation
    // the SOS iterations and the
    // switches of the reference command.
    ParamTable {
        command: "denoise",
        defaults: "",
        params: &[
            f("modulation", "Modulation:", 0.0, 1.0, 1.0, 0.01, 2, "Strength of the denoising, 1 for the plain NL-Bayes"),
            i("sos", "SOS iterations:", 1, 20, 1, "Number of SOS iterations (1 disables them)"),
            f("rho", "Rho:", 0.0, 1.0, 0.2, 0.01, 2, "Step of the SOS loop, strictly between 0 and 1"),
            b("vst", "Anscombe transform (VST)", false, "Apply the generalised Anscombe variance stabilising transform first"),
            b("da3d", "DA3D final stage", false, "Run the DA3D final stage after the NL-Bayes pass (not with the Anscombe transform)"),
            b("indep", "Denoise each channel on its own", false, "Run the mono NL-Bayes on every channel instead of a joint one"),
            b("nocosmetic", "No cosmetic correction", false, "Skip the cosmetic correction the reference runs first"),
        ],
    },
    // the engine `split` (TStar channel extraction): the three mono files the channels are written to.
    ParamTable {
        command: "split",
        defaults: "red green blue",
        params: &[
            text(
                "files",
                "Files:",
                "red\ngreen\nblue",
                true,
                "The three mono files written, one per line, in red, green and blue order (empty: use the prefix)",
            ),
            text("prefix", "Prefix:", "", false, "Name stem of the three files when no name is given"),
        ],
    },
    // the engine `spcc` (TStar SPCCDialog): the sensor and filter curves of the calibration
    // the
    // white reference
    // the narrowband centres and the atmospheric model.
    // SASPro SSSCDialog: the three filters and the two light pollution / cut filters of the system
    // (no sensor curve), background neutralization and the number of stars measured.
    // SASPro AstrobinExportTab: the light frames, the values of the acquisition the headers do not
    // carry, the AstroBin IDs of the filters and the CSV written.
    // SASPro GaiaDatabaseDialog: the region of the sky downloaded (empty RA / Dec: the field of the
    // plate-solved image), the magnitude limit and the XP spectra.
    ParamTable {
        command: "gaia_library",
        defaults: "",
        params: &[
            Param {
                key: "action",
                label: "Action:",
                kind: ParamKind::Choice {
                    options: &[("download", "Download region"), ("status", "Show library status"), ("clear", "Clear library")],
                    default: "download",
                },
                tooltip: "What the library does",
            },
            text("ra", "RA (deg):", "", false, "Centre of the region; empty: the centre of the plate-solved image"),
            text("dec", "Dec (deg):", "", false, "Centre of the region; empty: the centre of the plate-solved image"),
            f("radius", "Radius (deg):", 0.05, 10.0, 1.0, 0.05, 2, "Radius of the region (the image: its half diagonal)"),
            f("mag", "Limit magnitude (G):", 6.0, 20.0, 15.5, 0.1, 1, "Faintest star downloaded"),
            b("xp", "Download the XP spectra", true, "The sampled Gaia XP spectra of the stars that have them"),
            i("max", "Max stars:", 100, 500000, 20000, "Most stars downloaded, brightest first"),
        ],
    },
    ParamTable {
        command: "astrobin_export",
        defaults: "",
        params: &[
            path("frames_dir", "Light frames folder:", true, "The folder of the light frames (FITS, XISF)"),
            path("frames_files", "Add files:", true, "Light frames added one by one"),
            text("fnumber", "f/number:", "", false, "Focal ratio of the telescope (e.g. 4.0)"),
            text("darks", "Darks (#):", "", false, "Number of dark frames, when the headers do not say"),
            text("flats", "Flats (#):", "", false, "Number of flat frames, when the headers do not say"),
            text("flatdarks", "Flat-darks (#):", "", false, "Number of flat-dark frames, when the headers do not say"),
            text("bias", "Bias (#):", "", false, "Number of bias frames, when the headers do not say"),
            text("bortle", "Bortle:", "", false, "Bortle class of the site (0-9)"),
            text("sqm", "Mean SQM:", "", false, "Mean sky brightness, e.g. 21.30"),
            text("fwhm", "Mean FWHM:", "", false, "Mean FWHM of the frames, e.g. 2.10"),
            text("filters", "Filter IDs:", "", true, "AstroBin ID of each filter name, one per line: Ha=4655"),
            b("noon", "Group nights noon to noon", false, "A frame taken after midnight belongs to the evening before"),
            text("out", "Save CSV as:", "astrobin_acquisitions.csv", false, "Beside the frames unless a full path is given"),
        ],
    },
    ParamTable {
        command: "sssc_calibrate",
        defaults: "",
        params: &[
            text("r_filter", "R Filter:", "", false, "Transmission curve of the red filter"),
            text("g_filter", "G Filter:", "", false, "Transmission curve of the green filter"),
            text("b_filter", "B Filter:", "", false, "Transmission curve of the blue filter"),
            text("lp1", "LP / Cut Filter 1:", "", false, "Optional light pollution or IR/UV cut filter"),
            text("lp2", "LP / Cut Filter 2:", "", false, "Optional second light pollution or cut filter"),
            b("neutralize", "BG Neutralize", false, "Bring the three backgrounds together before the photometry"),
            i("maxstars", "Max stars:", 10, 5000, 500, "Gaia stars of the field fetched and measured"),
        ],
    },
    ParamTable {
        command: "spcc",
        defaults: "-catalog=gaia",
        params: &[
            Param {
                key: "catalog",
                label: "Catalogue:",
                kind: ParamKind::Choice { options: &[("gaia", "Gaia DR3"), ("localgaia", "Local Gaia catalogue")], default: "gaia" },
                tooltip: "The star catalogue the spectra are taken from",
            },
            text(
                "white_ref",
                "White reference (SED):",
                "",
                false,
                "Stellar SED of the white point (e.g. G2V), empty for the catalogue default",
            ),
            text("mono_sensor", "Mono sensor (QE curve):", "", false, "Quantum efficiency curve of the mono sensor"),
            text("osc_sensor", "OSC sensor (QE curve):", "", false, "Quantum efficiency curve of the colour sensor"),
            text("r_filter", "R filter:", "", false, "Transmission curve of the red filter"),
            text("g_filter", "G filter:", "", false, "Transmission curve of the green filter"),
            text("b_filter", "B filter:", "", false, "Transmission curve of the blue filter"),
            text("osc_filter", "OSC filter:", "", false, "Transmission curve of the light-pollution filter of a colour sensor"),
            text("osc_lpf", "LP / cut filter:", "", false, "A second filter curve combined with the OSC one"),
            b(
                "narrowband",
                "Narrowband filters",
                false,
                "Calibrate the three channels from the narrowband centres instead of a broadband sensor",
            ),
            f("rwl", "R centre (nm):", 0.0, 2000.0, 0.0, 1.0, 1, "Central wavelength of the red narrowband filter (0: unset)"),
            f("gwl", "G centre (nm):", 0.0, 2000.0, 0.0, 1.0, 1, "Central wavelength of the green narrowband filter (0: unset)"),
            f("bwl", "B centre (nm):", 0.0, 2000.0, 0.0, 1.0, 1, "Central wavelength of the blue narrowband filter (0: unset)"),
            f(
                "bgtol_lo",
                "Background tolerance, low:",
                0.1,
                10.0,
                0.1,
                0.1,
                2,
                "Lower background tolerance of the star selection (Pipeline -bgtol=)",
            ),
            f("bgtol_hi", "Background tolerance, high:", 0.1, 10.0, 10.0, 0.1, 2, "Upper background tolerance of the star selection"),
            b("atmos", "Atmospheric correction", false, "Correct the extinction of the atmosphere"),
            f("obs_height", "Observer height (m):", 0.0, 9000.0, 0.0, 10.0, 1, "Height above sea level of the observation"),
            f("pressure_hpa", "Pressure (hPa):", 0.0, 1100.0, 0.0, 1.0, 1, "Atmospheric pressure of the observation (0: standard)"),
            b("pressure_is_slp", "Pressure at sea level", false, "The pressure is a sea-level value"),
            Param {
                key: "bg_method",
                label: "Background Method:",
                kind: ParamKind::Choice {
                    options: &[("none", "None"), ("simple", "Simple"), ("poly2", "Poly2"), ("poly3", "Poly3")],
                    default: "none",
                },
                tooltip: "Background model removed from every channel before the stars are measured",
            },
            b(
                "matrix",
                "Estimate full 3x3 correction matrix",
                false,
                "Fit the colour matrix in the R/G, B/G ratio space instead of three factors",
            ),
            Param {
                key: "gradient",
                label: "Gradient Surface Method:",
                kind: ParamKind::Choice { options: &[("", "Off"), ("poly2", "poly2"), ("poly3", "poly3")], default: "" },
                tooltip: "Remove the chromatic gradient after the calibration with a surface of this degree",
            },
        ],
    },
    // The sky map viewer: the map file, the projection of the drawing and the size of the image.
    ParamTable {
        command: "healpix",
        defaults: "map.fits -out=skymap.fit -proj=aitoff -w=2048 -interp=bilinear",
        params: &[
            path("input", "Map file:", false, "A FITS map of the sphere, either an image or the first column of a binary table"),
            text("out", "Output file:", "skymap.fit", false, "The FITS image written"),
            Param {
                key: "projection",
                label: "Projection:",
                kind: ParamKind::Choice { options: SKY_PROJECTIONS, default: "aitoff" },
                tooltip: "Projection of the drawing; the tangent one is centred on a field of the sky",
            },
            i("width", "Width (px):", 64, 16384, 2048, "Width of the image written"),
            i("height", "Height (px):", 0, 16384, 0, "Height of the image written; 0 takes the shape of the projection"),
            f("scale_deg", "Pixel size (deg):", 0.001, 10.0, 0.5, 0.01, 3, "Angular size of a pixel of the tangent projection"),
            text("centre", "Centre lon,lat (deg):", "", false, "Centre of the field in degrees, longitude first"),
            Param {
                key: "interpolation",
                label: "Sampling:",
                kind: ParamKind::Choice { options: MAP_SAMPLING, default: "bilinear" },
                tooltip: "How the value of a direction is read from the cells of the map",
            },
            Param {
                key: "frame",
                label: "Output frame:",
                kind: ParamKind::Choice { options: MAP_FRAMES, default: "map" },
                tooltip: "Coordinates of the drawing; the frame of the map keeps it unchanged",
            },
            i("channel", "Component:", 0, 63, 0, "Which row of the table is drawn, when the map holds several"),
            f("fill", "Outside value:", -1.0e9, 1.0e9, 0.0, 0.01, 3, "Value given to the pixels the projection leaves empty"),
        ],
    },
    // TStar WCSMosaicDialog (the engine `wcs_mosaic_builder`): the plate-solved frames and the
    // mosaic written.
    ParamTable {
        command: "wcs_mosaic_builder",
        defaults: "a.fit b.fit -out=mosaic.fit",
        params: &[
            text("files", "Frames:", "a.fit b.fit", true, "Two or more plate-solved FITS frames, one per line"),
            text("out", "Output file:", "mosaic.fit", false, "The mosaic FITS written"),
        ],
    },
    // the engine `rgbalign` (the channel alignment of the colour image menu): the registration
    // method of the three channels.
    ParamTable {
        command: "rgbalign",
        defaults: "-global",
        params: &[Param {
            key: "method",
            label: "Method:",
            kind: ParamKind::Choice {
                options: &[
                    ("global", "Global star registration"),
                    ("psf", "One star (needs a selection)"),
                    ("dft", "Image pattern (needs a selection)"),
                    ("kombat", "KOMBAT (needs a selection)"),
                ],
                default: "global",
            },
            tooltip: "Registration method of the three channels",
        }],
    },
    // the engine `hdr`: the exposure frames and the feathering of the saturation masks.
    ParamTable {
        command: "hdr",
        defaults: "long.fit short.fit -feather=4",
        params: &[
            text("files", "Exposure frames:", "long.fit short.fit", true, "The FITS frames to compose, one per line, at least two"),
            i("feather", "Mask feather (px):", 0, 100, 4, "Growth and transition width of the saturated and non-linear pixel masks"),
        ],
    },
    // ------------------------------------------------------------------ star detection
    // TStar StarDetectionDialog: the layer the stars are measured on and the size of the list.
    ParamTable {
        command: "findstar",
        defaults: "",
        params: &[
            Param {
                key: "layer",
                label: "Channel:",
                kind: ParamKind::IntChoice { options: &[(0, "Red (or the only channel)"), (1, "Green"), (2, "Blue")], default: 1 },
                tooltip: "Layer the stars are detected on; a mono frame ignores it",
            },
            i("maxstars", "Maximum stars:", 0, 2000, 0, "Upper bound of the list (0 keeps every detection)"),
            path("out", "Star list:", true, "Where the .lst list is saved (empty: <frame>.lst next to the frame)"),
        ],
    },
    // TStar StarFinderSettings dialog: the parameters of the detection shared by every command.
    ParamTable {
        command: "seqfindstar",
        defaults: "lights_",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence whose frames are measured"),
            Param {
                key: "layer",
                label: "Channel:",
                kind: ParamKind::IntChoice { options: &[(0, "Red"), (1, "Green (default)"), (2, "Blue")], default: 1 },
                tooltip: "Layer the stars are detected on; a mono sequence ignores it",
            },
            i("maxstars", "Maximum stars:", 0, 2000, 0, "Upper bound of every list (0 keeps every detection)"),
        ],
    },
    // TStar SequenceApplyRegistrationDialog: how the stored registration is resampled.
    ParamTable {
        command: "seqapplyreg",
        defaults: "lights_ r_",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence whose registration data are applied"),
            text("prefix", "Output prefix:", "r_", false, "Prefix of the registered frames"),
            f("scale", "Output scale:", 0.1, 3.0, 1.0, 0.05, 2, "Resampling factor of the registered frames"),
            i("layer", "Registration layer:", 0, 2, 0, "Layer whose registration data are used"),
            Param {
                key: "framing",
                label: "Framing:",
                kind: ParamKind::Choice {
                    options: &[("current", "Current"), ("min", "Minimum"), ("max", "Maximum"), ("cog", "Centre of gravity")],
                    default: "current",
                },
                tooltip: "How the output frame is chosen when the images move",
            },
            Param {
                key: "interp",
                label: "Interpolation:",
                kind: ParamKind::Choice {
                    options: &[
                        ("nearest", "Nearest neighbour"),
                        ("linear", "Linear"),
                        ("cubic", "Cubic"),
                        ("area", "Area"),
                        ("lanczos4", "Lanczos4"),
                        ("none", "None (whole-pixel shift)"),
                    ],
                    default: "lanczos4",
                },
                tooltip: "Interpolation kernel of the resampling",
            },
            b("noclamp", "No clamping", false, "Disable the clamping of the cubic and Lanczos4 rings"),
            text("filter_fwhm", "FWHM filter:", "", false, "Drop the frames above this FWHM: 1.5, 50% or 1k"),
            text("filter_round", "Roundness filter:", "", false, "Drop the frames below this roundness"),
            text("filter_quality", "Quality filter:", "", false, "Drop the frames below this star quality"),
            text("filter_background", "Background filter:", "", false, "Drop the frames above this background level"),
            text("filter_nbstars", "Stars filter:", "", false, "Drop the frames with fewer stars"),
            b("filter_incl", "Keep only the included frames", false, "Apply the registration only to the frames marked in the sequence"),
            b("drizzle", "Drizzle", false, "Resample with the drizzle kernel instead of the interpolation"),
            f("pixfrac", "Pixel fraction:", 0.0, 1.0, 1.0, 0.05, 2, "Drizzle drop size in output pixels"),
            Param {
                key: "kernel",
                label: "Drizzle kernel:",
                kind: ParamKind::Choice {
                    options: &[
                        ("square", "Square"),
                        ("point", "Point"),
                        ("gaussian", "Gaussian"),
                        ("turbo", "Turbo"),
                        ("lanczos2", "Lanczos2"),
                        ("lanczos3", "Lanczos3"),
                    ],
                    default: "square",
                },
                tooltip: "Kernel of the drizzle drops",
            },
            path("flat", "Weight map:", true, "Master flat used as the initial drizzle weight map"),
        ],
    },
    // the engine `seqsubsky`: the same model rows as the single frame window, per sequence.
    ParamTable {
        command: "seqsubsky",
        defaults: "lights_ 3",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence whose frames are corrected"),
            Param {
                key: "method",
                label: "Model:",
                kind: ParamKind::Choice {
                    options: &[("poly", "Polynomial"), ("rbf", "Thin-plate spline (RBF)"), ("auto", "Automatic (sample free)")],
                    default: "poly",
                },
                tooltip: "Polynomial of degree 1 to 4, thin-plate spline, or the sample-free automatic model",
            },
            i("degree", "Polynomial degree:", 1, 4, 3, "Degree of the polynomial model"),
            i("auto_degree", "Polynomial degree (automatic):", 1, 6, 1, "Degree of the polynomial of the automatic model"),
            i("samples", "Samples per row:", 2, 1000, 20, "Columns of the automatic grid of samples"),
            f("tolerance", "Sample tolerance:", 0.0, 50.0, 1.0, 0.1, 2, "How far above the median a sample may be before it is dropped"),
            f("smooth", "Spline smoothness:", 0.0, 1.0, 0.5, 0.01, 2, "Smoothing of the thin-plate spline"),
            b("dither", "Dither", false, "Dither the correction, as the reference does on a sequence"),
            Param {
                key: "mode",
                label: "Correction:",
                kind: ParamKind::Choice {
                    options: &[("subtract", "Subtract the model"), ("divide", "Divide by the model")],
                    default: "subtract",
                },
                tooltip: "How the automatic model is applied to the frames",
            },
            f("scale", "Model scale:", 1.0, 10.0, 5.0, 0.1, 1, "Relative scale of the automatic model, higher is smoother"),
            f("smoothness", "Model smoothness:", 0.0, 10.0, 1.0, 0.1, 1, "Extra regularisation of the automatic model"),
            b("protect", "Protect structures", true, "Keep the objects brighter than the model out of it"),
            f("protect_threshold", "Protection threshold:", 0.0, 1.0, 0.05, 0.005, 3, "Brightness above the model treated as a structure"),
            f("protect_amount", "Protection growth:", 0.0, 1.0, 0.5, 0.01, 2, "How far the protection mask grows"),
            b("simplified", "Stiff polynomial first", false, "Fit a polynomial first and remove it, then the multiscale model"),
            Param {
                key: "downsample",
                label: "Working scale:",
                kind: ParamKind::IntChoice { options: &[(1, "Full"), (2, "Half"), (4, "Quarter"), (8, "Eighth")], default: 4 },
                tooltip: "Internal working scale of the automatic model",
            },
        ],
    },
    // TStar CometRegistrationDialog: the two picks of the comet on two frames.
    ParamTable {
        command: "register_comet",
        defaults: "lights_",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence whose registration data receive the comet shift"),
            i("frame1", "First frame:", 1, 1000000, 1, "Index of the first frame the comet was picked on"),
            f("x1", "Column 1:", 0.0, 100000.0, 0.0, 1.0, 1, "Column of the comet on the first frame"),
            f("y1", "Row 1:", 0.0, 100000.0, 0.0, 1.0, 1, "Row of the comet on the first frame"),
            i("frame2", "Second frame:", 1, 1000000, 2, "Index of the second frame the comet was picked on"),
            f("x2", "Column 2:", 0.0, 100000.0, 0.0, 1.0, 1, "Column of the comet on the second frame"),
            f("y2", "Row 2:", 0.0, 100000.0, 0.0, 1.0, 1, "Row of the comet on the second frame"),
        ],
    },
    // TStar bundle export: the frames, the bundle file and the sample format of the extensions.
    ParamTable {
        command: "fits_bundle",
        defaults: "-out=bundle.fit frame.fit",
        params: &[
            text("files", "Frames:", "", true, "The FITS frames to bundle, one per line (or separated by commas)"),
            path("out", "Bundle file:", false, "The FITS file that receives the frames as extensions"),
            b("separate", "One extension per frame", false, "Write every frame as its own image extension instead of a cube"),
            Param {
                key: "format",
                label: "Sample format:",
                kind: ParamKind::Choice {
                    options: &[("f32", "32-bit float"), ("f64", "64-bit float"), ("u16", "16-bit integer"), ("u8", "8-bit integer")],
                    default: "f32",
                },
                tooltip: "Sample format of the extensions",
            },
        ],
    },
    ParamTable {
        command: "project_save",
        defaults: "",
        params: &[path("path", "Project file:", true, "Where the .astrot_project.json is saved (empty: the current project)")],
    },
    ParamTable { command: "project_close", defaults: "", params: &[] },
    // The table document of the suite: the action, then the fields the chosen action reads.
    ParamTable {
        command: "table",
        defaults: "new table col1,col2",
        params: &[
            Param {
                key: "action",
                label: "Action:",
                kind: ParamKind::Choice {
                    options: &[
                        ("new", "New table"),
                        ("add", "Add row"),
                        ("delete", "Delete row"),
                        ("clear", "Clear rows"),
                        ("save", "Save"),
                        ("list", "List"),
                    ],
                    default: "new",
                },
                tooltip: "What the command does on the table documents of the session",
            },
            text("name", "Table:", "table", false, "Name of the table document"),
            text("columns", "Columns:", "col1,col2", false, "Column names, separated by commas (new)"),
            text("fields", "Row:", "", false, "Values of the row, separated by commas (add)"),
            i("row", "Row number:", 0, 1000000, 0, "Row to delete, counted from zero (delete)"),
            path("file", "Save to:", true, "The comma separated file that receives the table (save)"),
        ],
    },
    // The star measurements: every command of the photometry family, on the image or on a sequence.
    ParamTable {
        command: "psf",
        defaults: "",
        params: &[ichoice("channel", "Channel:", &[(0, "First channel"), (1, "Second channel"), (2, "Third channel")], 0)],
    },
    ParamTable {
        command: "seqpsf",
        defaults: "lights_",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence whose frames are measured"),
            ichoice("channel", "Channel:", &[(0, "First channel"), (1, "Second channel"), (2, "Third channel")], 0),
            text("at", "Position:", "", false, "x,y of the star (empty: the selection of the image)"),
            b("followstar", "Follow the star", false, "Track the star instead of using a fixed box"),
        ],
    },
    ParamTable {
        command: "setmag",
        defaults: "0",
        params: &[f("magnitude", "Magnitude:", -10.0, 40.0, 0.0, 0.1, 3, "Magnitude stored in the FITS header of the star")],
    },
    ParamTable {
        command: "seqsetmag",
        defaults: "0",
        params: &[
            f("magnitude", "Magnitude:", -10.0, 40.0, 0.0, 0.1, 3, "Magnitude stored in the FITS headers of the sequence"),
            text("sequence", "Sequence:", "", false, "Sequence to write (empty: the last one measured)"),
        ],
    },
    ParamTable {
        command: "ssr",
        defaults: "",
        params: &[f(
            "knoise",
            "Noise coefficient:",
            -5.0,
            5.0,
            -0.1,
            0.05,
            2,
            "The stars are painted with median + knoise * background noise",
        )],
    },
    ParamTable {
        command: "setphot",
        defaults: "",
        params: &[
            f(
                "inner",
                "Inner radius:",
                -1.0,
                200.0,
                -1.0,
                0.5,
                1,
                "Inner radius of the annulus, in pixels (negative: keep the current one)",
            ),
            f(
                "outer",
                "Outer radius:",
                -1.0,
                300.0,
                -1.0,
                0.5,
                1,
                "Outer radius of the annulus, in pixels (negative: keep the current one)",
            ),
            f("aperture", "Aperture:", -1.0, 200.0, -1.0, 0.5, 1, "Radius of the aperture, in pixels (negative: keep the current one)"),
            f("gain", "Gain:", -1.0, 10.0, -1.0, 0.1, 2, "Gain of the camera, in electrons per ADU (negative: keep the current one)"),
            f("force", "Dynamic ratio:", -1.0, 10.0, -1.0, 0.1, 2, "Minimum ratio between the peak and the background of a star"),
            i("min", "Minimum value:", -65536, 65534, -65536, "Samples below this value are not measured"),
            i("max", "Maximum value:", -1, 65535, -1, "Samples above this value are saturated (negative: keep the current one)"),
        ],
    },
    ParamTable {
        command: "catmag",
        defaults: "",
        params: &[
            f("reftemp", "Reference temperature:", 1000.0, 40000.0, 5555.0, 50.0, 0, "Temperature of the reference star, in kelvin"),
            f("dtemp", "Temperature spread:", 0.0, 5000.0, 500.0, 10.0, 0, "Half width of the temperature range, in kelvin"),
            b("limit_temperature", "Limit by temperature", false, "Keep only the stars whose colour matches the range"),
        ],
    },
    ParamTable {
        command: "catquery",
        defaults: "",
        params: &[
            text("catalog", "Catalogue:", "gaia", false, "Catalogue to query"),
            text("ra", "RA:", "", false, "Right ascension of the centre, in degrees (empty: the centre of the frame)"),
            text("dec", "Dec:", "", false, "Declination of the centre, in degrees (empty: the centre of the frame)"),
            text("radius", "Radius:", "", false, "Radius of the query, in degrees (empty: half the field of view)"),
            text("limitmag", "Limit magnitude:", "", false, "Faintest magnitude to keep (empty: every star of the query)"),
            text("obscode", "Observatory code:", "", false, "Three letter code of the observatory, for the ephemerides"),
            path("out", "Save to:", true, "The comma separated file that receives the stars"),
        ],
    },
    ParamTable {
        command: "icc_assign",
        defaults: "sRGB",
        params: &[
            text("profile", "Profile:", "sRGB", false, "Built-in colour space or path of an ICC profile"),
            Param {
                key: "intent",
                label: "Rendering intent:",
                kind: ParamKind::Choice {
                    options: &[
                        ("perceptual", "Perceptual"),
                        ("relative", "Relative colorimetric"),
                        ("saturation", "Saturation"),
                        ("absolute", "Absolute colorimetric"),
                    ],
                    default: "perceptual",
                },
                tooltip: "How the colours are mapped into the profile",
            },
        ],
    },
    ParamTable {
        command: "icc_convert_to",
        defaults: "sRGB",
        params: &[
            text("profile", "Profile:", "sRGB", false, "Built-in colour space or path of an ICC profile"),
            Param {
                key: "intent",
                label: "Rendering intent:",
                kind: ParamKind::Choice {
                    options: &[
                        ("perceptual", "Perceptual"),
                        ("relative", "Relative colorimetric"),
                        ("saturation", "Saturation"),
                        ("absolute", "Absolute colorimetric"),
                    ],
                    default: "perceptual",
                },
                tooltip: "How the colours are mapped into the profile",
            },
        ],
    },
    ParamTable { command: "icc_remove", defaults: "", params: &[] },
    // The measurements and the display levels.
    ParamTable {
        command: "tilt",
        defaults: "",
        params: &[b("clear", "Clear the tilt information", false, "Forget what the last measurement found")],
    },
    ParamTable {
        command: "seqtilt",
        defaults: "lights_",
        params: &[text("sequence", "Sequence:", "lights_", false, "Sequence whose frames are measured")],
    },
    ParamTable {
        command: "disto",
        defaults: "",
        params: &[b("clear", "Clear the distortion information", false, "Forget what the last measurement found")],
    },
    ParamTable {
        command: "visu",
        defaults: "0 65535",
        params: &[
            i("low", "Black point:", 0, 65535, 0, "Level shown as black"),
            i("high", "White point:", 1, 65535, 65535, "Level shown as white"),
        ],
    },
    ParamTable {
        command: "inspector",
        defaults: "",
        params: &[text("name", "Name:", "", false, "Prefix of the nine panel files (empty: the reference one)")],
    },
    ParamTable {
        command: "seqgps",
        defaults: "lights_",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence whose frames carry the solution"),
            i("crop", "Crop:", 0, 1000, 6, "Pixels cropped on every side before the solve"),
        ],
    },
    ParamTable {
        command: "pyscript",
        defaults: "script.py",
        params: &[
            b("async", "Run in the background", false, "Do not wait for the script to finish"),
            path("script", "Script:", true, "The script to run"),
            text("arguments", "Arguments:", "", false, "Arguments of the script, separated by spaces"),
        ],
    },
    // The multipoint registration and stacking of a planetary sequence: the same options on the
    // three commands, each showing the ones it reads.
    ParamTable {
        command: "mpp",
        defaults: "lights_",
        params: &[
            text("seqname", "Sequence:", "lights_", false, "Sequence to register and stack"),
            path("out", "Output:", true, "Frame that receives the stack"),
            f("scale", "Scale:", 1.0, 3.0, 1.0, 0.05, 2, "Scaling applied to the frames of the stack"),
            i("stack_percent", "Frames kept:", 0, 100, 100, "Percentage of the best frames that enter the stack (0: use the count)"),
            i("stack_frames", "Frames:", -1, 100000, -1, "How many of the best frames enter the stack (negative: use the percentage)"),
            Param {
                key: "engine",
                label: "Engine:",
                kind: ParamKind::Choice { options: &[("patch", "Patch"), ("warp", "Warp")], default: "patch" },
                tooltip: "How the aligned frames are warped onto the reference",
            },
            Param {
                key: "debayer",
                label: "Debayer:",
                kind: ParamKind::Choice {
                    options: &[
                        ("bilinear", "Bilinear"),
                        ("vng", "VNG"),
                        ("ahd", "AHD"),
                        ("amaze", "AMaZE"),
                        ("dcb", "DCB"),
                        ("hphd", "HPHD"),
                        ("igv", "IGV"),
                        ("lmmse", "LMMSE"),
                        ("rcd", "RCD"),
                    ],
                    default: "lmmse",
                },
                tooltip: "Demosaicing of the colour frames of the stack",
            },
            Param {
                key: "align",
                label: "Alignment:",
                kind: ParamKind::Choice { options: &[("planet", "Planet"), ("surface", "Surface")], default: "planet" },
                tooltip: "Whether the reference is a small object on dark sky or a filled surface",
            },
            i("half_box", "Half box:", 4, 200, 24, "Half width of the alignment points, in pixels"),
            i("search_width", "Search width:", 1, 200, 14, "How far every alignment point is searched, in pixels"),
            i("search_global", "Global search:", 0, 400, 34, "Width of the search of the whole frame, in pixels"),
            i("ref_percent", "Reference frames:", 1, 100, 5, "Percentage of the frames averaged into the reference"),
            i("register_percent", "Registered frames:", 1, 100, 100, "Percentage of the frames that are registered"),
            i("min_brightness", "Minimum brightness:", 0, 65535, 10, "Brightness below which an alignment point is dropped"),
            i("min_contrast", "Minimum contrast:", 0, 65535, 0, "Contrast below which an alignment point is dropped"),
            f("min_structure", "Minimum structure:", 0.0, 1.0, 0.04, 0.01, 3, "Structure below which an alignment point is dropped"),
            f("shift_smooth", "Shift smoothing:", 0.0, 20.0, 2.5, 0.1, 1, "Radius of the smoothing of the local shifts (0: no smoothing)"),
            i("ap_step", "Alignment point step:", 0, 400, 0, "Distance of the alignment points, in pixels (0: automatic)"),
            i("refine_frames", "Refinement frames:", 0, 1000, 0, "Frames averaged to refine the reference (0: automatic)"),
            b("skip_failed_aps", "Skip failed points", false, "Leave out the alignment points that could not be placed"),
            b("no_shifts", "No local shifts", false, "Use one shift per frame instead of the local ones"),
            b("no_normalize", "No frame normalization", false, "Stack the frames without normalising their brightness"),
            b("no_float_rank", "Integer ranking", false, "Rank the frames on integer samples"),
            b("no_seed", "No seed", false, "Do not seed the alignment with the existing registration"),
            b("zero_mean", "Zero mean", false, "Subtract the mean of every alignment point"),
            b("no_refine", "No reference refinement", false, "Keep the reference found by the first pass"),
            b("out_32b", "32-bit output", false, "Write the stack as 32-bit floats"),
            Param {
                key: "avi_bayer",
                label: "AVI bayer pattern:",
                kind: ParamKind::Choice {
                    options: &[
                        ("auto", "Automatic"),
                        ("none", "None"),
                        ("rggb", "RGGB"),
                        ("bggr", "BGGR"),
                        ("gbrg", "GBRG"),
                        ("grbg", "GRBG"),
                    ],
                    default: "auto",
                },
                tooltip: "Pattern of the colour frames read from a video",
            },
            f("bg_fraction", "Background fraction:", 0.0, 1.0, 0.3, 0.01, 2, "Fraction of the frame the background is measured on"),
            f("bg_blend", "Background blend:", 0.0, 1.0, 0.2, 0.01, 2, "Threshold under which the patches of the background are blended"),
        ],
    },
    ParamTable {
        command: "register_mpp",
        defaults: "lights_",
        params: &[
            text("seqname", "Sequence:", "lights_", false, "Sequence to register"),
            Param {
                key: "align",
                label: "Alignment:",
                kind: ParamKind::Choice { options: &[("planet", "Planet"), ("surface", "Surface")], default: "planet" },
                tooltip: "Whether the reference is a small object on dark sky or a filled surface",
            },
            i("half_box", "Half box:", 4, 200, 24, "Half width of the alignment points, in pixels"),
            i("search_width", "Search width:", 1, 200, 14, "How far every alignment point is searched, in pixels"),
            i("search_global", "Global search:", 0, 400, 34, "Width of the search of the whole frame, in pixels"),
            i("ref_percent", "Reference frames:", 1, 100, 5, "Percentage of the frames averaged into the reference"),
            i("register_percent", "Registered frames:", 1, 100, 100, "Percentage of the frames that are registered"),
            i("min_brightness", "Minimum brightness:", 0, 65535, 10, "Brightness below which an alignment point is dropped"),
            i("min_contrast", "Minimum contrast:", 0, 65535, 0, "Contrast below which an alignment point is dropped"),
            f("min_structure", "Minimum structure:", 0.0, 1.0, 0.04, 0.01, 3, "Structure below which an alignment point is dropped"),
            f("shift_smooth", "Shift smoothing:", 0.0, 20.0, 2.5, 0.1, 1, "Radius of the smoothing of the local shifts (0: no smoothing)"),
            i("ap_step", "Alignment point step:", 0, 400, 0, "Distance of the alignment points, in pixels (0: automatic)"),
            i("refine_frames", "Refinement frames:", 0, 1000, 0, "Frames averaged to refine the reference (0: automatic)"),
            b("fast_changing", "Fast changing object", false, "The object changes between the frames"),
            b("no_shifts", "No local shifts", false, "Use one shift per frame instead of the local ones"),
            b("no_normalize", "No frame normalization", false, "Compare the frames without normalising their brightness"),
            b("no_float_rank", "Integer ranking", false, "Rank the frames on integer samples"),
            b("no_seed", "No seed", false, "Do not seed the alignment with the existing registration"),
            b("zero_mean", "Zero mean", false, "Subtract the mean of every alignment point"),
            b("no_refine", "No reference refinement", false, "Keep the reference found by the first pass"),
            Param {
                key: "avi_bayer",
                label: "AVI bayer pattern:",
                kind: ParamKind::Choice {
                    options: &[
                        ("auto", "Automatic"),
                        ("none", "None"),
                        ("rggb", "RGGB"),
                        ("bggr", "BGGR"),
                        ("gbrg", "GBRG"),
                        ("grbg", "GRBG"),
                    ],
                    default: "auto",
                },
                tooltip: "Pattern of the colour frames read from a video",
            },
        ],
    },
    ParamTable {
        command: "stack_mpp",
        defaults: "lights_",
        params: &[
            text("seqname", "Sequence:", "lights_", false, "Sequence to stack"),
            path("out", "Output:", true, "Frame that receives the stack"),
            f("scale", "Scale:", 1.0, 3.0, 1.0, 0.05, 2, "Scaling applied to the frames of the stack"),
            i("stack_percent", "Frames kept:", 0, 100, 100, "Percentage of the best frames that enter the stack (0: use the count)"),
            i("stack_frames", "Frames:", -1, 100000, -1, "How many of the best frames enter the stack (negative: use the percentage)"),
            Param {
                key: "engine",
                label: "Engine:",
                kind: ParamKind::Choice { options: &[("patch", "Patch"), ("warp", "Warp")], default: "patch" },
                tooltip: "How the aligned frames are warped onto the reference",
            },
            Param {
                key: "debayer",
                label: "Debayer:",
                kind: ParamKind::Choice {
                    options: &[
                        ("bilinear", "Bilinear"),
                        ("vng", "VNG"),
                        ("ahd", "AHD"),
                        ("amaze", "AMaZE"),
                        ("dcb", "DCB"),
                        ("hphd", "HPHD"),
                        ("igv", "IGV"),
                        ("lmmse", "LMMSE"),
                        ("rcd", "RCD"),
                    ],
                    default: "lmmse",
                },
                tooltip: "Demosaicing of the colour frames of the stack",
            },
            f("bg_fraction", "Background fraction:", 0.0, 1.0, 0.3, 0.01, 2, "Fraction of the frame the background is measured on"),
            f("bg_blend", "Background blend:", 0.0, 1.0, 0.2, 0.01, 2, "Threshold under which the patches of the background are blended"),
            b("skip_failed_aps", "Skip failed points", false, "Leave out the alignment points that could not be placed"),
            b("out_32b", "32-bit output", false, "Write the stack as 32-bit floats"),
        ],
    },
    // The Fourier transform and its inverse: the two documents the transform is written to.
    ParamTable {
        command: "fftd",
        defaults: "modulus phase",
        params: &[
            text("modulus", "Modulus:", "modulus", false, "Name of the document that receives the modulus"),
            text("phase", "Phase:", "phase", false, "Name of the document that receives the phase"),
        ],
    },
    ParamTable {
        command: "ffti",
        defaults: "modulus phase",
        params: &[
            text("modulus", "Modulus:", "modulus", false, "Document holding the modulus"),
            text("phase", "Phase:", "phase", false, "Document holding the phase"),
        ],
    },
    // The intensity profile along a line, on the image or on a sequence.
    ParamTable {
        command: "profile",
        defaults: "-from=0,0 -to=0,0",
        params: &[
            text("from", "From:", "0,0", false, "x,y of the start of the line"),
            text("to", "To:", "0,0", false, "x,y of the end of the line"),
            b("tri", "Three parallel cuts", false, "Average three cuts instead of one"),
            b("cfa", "Color plane", false, "Cut the samples of the colour plane instead of the channels"),
            b("arcsec", "Angles", false, "Read the abscissae in arcseconds instead of pixels"),
            f("width", "Width:", 0.0, 100.0, 1.0, 0.5, 2, "Samples averaged across the line"),
            f("spacing", "Spacing:", 0.0, 100.0, 1.0, 0.5, 2, "Distance of the two side cuts"),
            Param {
                key: "layer",
                label: "Layer:",
                kind: ParamKind::Choice {
                    options: &[
                        ("", "Automatic"),
                        ("red", "Red"),
                        ("green", "Green"),
                        ("blue", "Blue"),
                        ("luminance", "Luminance"),
                        ("color", "Colour"),
                    ],
                    default: "",
                },
                tooltip: "Layer the profile is measured on",
            },
            b("savedat", "Save the profile", false, "Write the samples to a file"),
            path("filename", "Save to:", true, "File that receives the samples (empty: the name of the image)"),
            text("title", "Title:", "", false, "Title of the profile"),
        ],
    },
    ParamTable {
        command: "seqprofile",
        defaults: "lights_ -from=0,0 -to=0,0",
        params: &[
            text("sequence", "Sequence:", "lights_", false, "Sequence whose frames are measured"),
            text("from", "From:", "0,0", false, "x,y of the start of the line"),
            text("to", "To:", "0,0", false, "x,y of the end of the line"),
            b("tri", "Three parallel cuts", false, "Average three cuts instead of one"),
            b("cfa", "Color plane", false, "Cut the samples of the colour plane instead of the channels"),
            b("arcsec", "Angles", false, "Read the abscissae in arcseconds instead of pixels"),
            f("width", "Width:", 0.0, 100.0, 1.0, 0.5, 2, "Samples averaged across the line"),
            f("spacing", "Spacing:", 0.0, 100.0, 1.0, 0.5, 2, "Distance of the two side cuts"),
            Param {
                key: "layer",
                label: "Layer:",
                kind: ParamKind::Choice {
                    options: &[
                        ("", "Automatic"),
                        ("red", "Red"),
                        ("green", "Green"),
                        ("blue", "Blue"),
                        ("luminance", "Luminance"),
                        ("color", "Colour"),
                    ],
                    default: "",
                },
                tooltip: "Layer the profile is measured on",
            },
            b("savedat", "Save the profile", false, "Write the samples to a file"),
            path("filename", "Save to:", true, "File that receives the samples (empty: the name of the sequence)"),
            text("title", "Title:", "", false, "Title of the profile"),
        ],
    },
    ParamTable { command: "load_seq", defaults: "lights_", params: &[text("seq", "Sequence:", "lights_", false, "Sequence to load")] },
    ParamTable {
        command: "spcc_list",
        defaults: "oscsensor",
        params: &[Param {
            key: "list",
            label: "List:",
            kind: ParamKind::Choice {
                options: &[
                    ("oscsensor", "One shot colour sensors"),
                    ("monosensor", "Monochrome sensors"),
                    ("redfilter", "Red filters"),
                    ("greenfilter", "Green filters"),
                    ("bluefilter", "Blue filters"),
                    ("oscfilter", "One shot colour filters"),
                    ("osclpf", "One shot colour low pass filters"),
                    ("whiteref", "White references"),
                ],
                default: "oscsensor",
            },
            tooltip: "The list of the colour calibration database to print",
        }],
    },
    ParamTable {
        command: "gps",
        defaults: "",
        params: &[
            Param {
                key: "action",
                label: "Action:",
                kind: ParamKind::Choice {
                    options: &[
                        ("extract", "Extract the acquisition time"),
                        ("read", "Read the GPS metadata"),
                        ("header", "Timestamp of every row"),
                        ("row", "Timestamp of one row"),
                    ],
                    default: "extract",
                },
                tooltip: "What the command reads from the frame",
            },
            i("row", "Row:", 0, 1000000, 0, "Row whose timestamp is read"),
            Param {
                key: "moment",
                label: "Moment:",
                kind: ParamKind::Choice { options: &[("start", "Start"), ("middle", "Middle"), ("end", "End")], default: "middle" },
                tooltip: "Moment of the exposure the timestamp of the row refers to",
            },
            i("crop", "Crop:", 0, 6, 1, "Rows dropped on every side before the timestamp is read"),
        ],
    },
    ParamTable {
        command: "parse",
        defaults: "$NAME$",
        params: &[
            text("expression", "String:", "$NAME$", false, "The string to parse, with the keywords between dollar signs"),
            b("read", "Read the keywords", false, "Fill the keywords of the expression from the image instead of reading them"),
        ],
    },
    // The rotational gradient of the background.
    ParamTable {
        command: "rgradient",
        defaults: "100 100 1 0",
        params: &[
            f("xc", "Centre X:", 0.0, 100000.0, 100.0, 1.0, 2, "Abscissa of the centre, in pixels"),
            f("yc", "Centre Y:", 0.0, 100000.0, 100.0, 1.0, 2, "Ordinate of the centre, in pixels"),
            f("dr", "Radial shift:", 0.0, 1000.0, 1.0, 0.5, 2, "Radial shift applied before subtracting the rotated copy"),
            f("dalpha", "Rotation:", -180.0, 180.0, 0.0, 0.5, 2, "Angle of the rotation, in degrees"),
        ],
    },
    // The star finder of the measurement commands: everything the search reads.
    ParamTable {
        command: "setfindstar",
        defaults: "",
        params: &[
            b("reset", "Reset to the default values", false, "Forget every setting before reading the other rows"),
            i("radius", "Radius:", 3, 50, 5, "Radius searched around every sample"),
            f("sigma", "Sigma:", 0.05, 10.0, 1.0, 0.05, 2, "Threshold of the star search, in times the noise of the image"),
            f("minbeta", "Minimum beta:", 0.0, 10.0, 1.5, 0.05, 2, "Minimum beta of the Moffat profile of a star"),
            Param {
                key: "profile",
                label: "Profile:",
                kind: ParamKind::Choice { options: &[("gaussian", "Gaussian"), ("moffat", "Moffat")], default: "gaussian" },
                tooltip: "Profile fitted to the stars",
            },
            f("roundness", "Roundness:", 0.0, 0.95, 0.5, 0.01, 2, "Roundness under which a star is dropped"),
            f("focal", "Focal length:", 0.0, 10000.0, 0.0, 1.0, 1, "Focal length of the instrument, in millimetres"),
            f("pixelsize", "Pixel size:", 0.0, 50.0, 0.0, 0.1, 2, "Size of a pixel of the sensor, in micrometres"),
            Param {
                key: "relax",
                label: "Relax the checks:",
                kind: ParamKind::Choice { options: &[("off", "Off"), ("on", "On")], default: "off" },
                tooltip: "Accept the stars that fail the brightness and roundness checks",
            },
            i("convergence", "Convergence:", 1, 3, 1, "Passes of the fit of a star"),
            f("mina", "Minimum amplitude:", -1000000.0, 1000000.0, 0.0, 1.0, 0, "Amplitude under which a star is dropped (0: unlimited)"),
            f("maxa", "Maximum amplitude:", -1000000.0, 1000000.0, 0.0, 1.0, 0, "Amplitude above which a star is dropped (0: unlimited)"),
            f("maxr", "Maximum roundness:", 0.0, 1.0, 1.0, 0.01, 2, "Upper end of the accepted roundness"),
        ],
    },
    ParamTable {
        command: "register_dft",
        defaults: "lights_",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence to register"),
            i("layer", "Layer:", 0, 2, 0, "Layer the registration is computed on"),
        ],
    },
    ParamTable {
        command: "register_kombat",
        defaults: "lights_",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence to register"),
            i("layer", "Layer:", 0, 2, 0, "Layer the registration is computed on"),
            f("percent", "Movement:", 0.5, 5.0, 1.1, 0.05, 2, "How far a frame may move, as a fraction of its size"),
        ],
    },
    ParamTable {
        command: "register_3stars",
        defaults: "lights_",
        params: &[
            text("seq", "Sequence:", "lights_", false, "Sequence to register"),
            i("layer", "Layer:", 0, 2, 0, "Layer the stars are measured on"),
            text("at", "Stars:", "", true, "The stars the registration follows, x,y one per line"),
            b("onlyshift", "Shift only", false, "Align with the translation alone, without rotating"),
            b("followstar", "Follow the stars", false, "Track the stars frame after frame"),
            b("selected", "Selected frames only", false, "Register only the frames of the sequence that are selected"),
        ],
    },
    ParamTable {
        command: "extractchannel",
        defaults: "-channel=0",
        params: &[i("channel", "Channel:", 0, 2, 0, "0 red, 1 green, 2 blue (the plane kept and replicated)")],
    },
    ParamTable { command: "abs", defaults: "", params: &[] },
    ParamTable { command: "autocontrast", defaults: "", params: &[] },
    ParamTable { command: "autolevels", defaults: "", params: &[f("pct", "Pct:", 0.0, 100.0, 1.0, 0.01, 2, "stretch to percentiles")] },
    ParamTable { command: "autowb", defaults: "", params: &[] },
    ParamTable { command: "avgproj", defaults: "", params: &[] },
    ParamTable {
        command: "bgequalize",
        defaults: "",
        params: &[i("radius", "Radius:", 0, 1000, 50, "background equalization via local median")],
    },
    ParamTable {
        command: "bitand",
        defaults: "",
        params: &[f("threshold", "Threshold:", -1000.0, 1000.0, 0.5, 0.01, 2, "bitwise AND of first two channels as binary masks")],
    },
    ParamTable {
        command: "bitnot",
        defaults: "",
        params: &[f("threshold", "Threshold:", -1000.0, 1000.0, 0.5, 0.01, 2, "bitwise NOT (invert binary mask)")],
    },
    ParamTable {
        command: "bitor",
        defaults: "",
        params: &[f("threshold", "Threshold:", -1000.0, 1000.0, 0.5, 0.01, 2, "bitwise OR of first two channels as binary masks")],
    },
    // The one blend tool. The window is TStar Image Blending dialog; the linear blend of the
    // first two channels keeps its single alpha row and is reached with the empty file.
    ParamTable {
        command: "blend",
        defaults: "",
        params: &[
            Param {
                key: "file",
                label: "Image to blend",
                kind: ParamKind::View { optional: true },
                tooltip: "The frame laid on top; empty: the linear blend of the first two channels",
            },
            Param {
                key: "mode",
                label: "Blend Mode",
                kind: ParamKind::Choice { options: BLEND_MODES, default: "normal" },
                tooltip: "AstroT Image Blending: the nine blend modes",
            },
            f("opacity", "Opacity", 0.0, 1.0, 1.0, 0.01, 2, "Weight of the blended frame"),
            f("low", "Range low", 0.0, 1.0, 0.0, 0.01, 2, "Lower edge of the intensity range mask"),
            f("high", "Range high", 0.0, 1.0, 1.0, 0.01, 2, "Upper edge of the intensity range mask"),
            f("feather", "Feather", 0.0, 1.0, 0.0, 0.01, 2, "Softness of the range mask edges"),
            Param {
                key: "channel",
                label: "Channel",
                kind: ParamKind::Choice { options: BLEND_CHANNELS, default: "all" },
                tooltip: "Channel the blend is limited to",
            },
        ],
    },
    ParamTable {
        command: "borderfill",
        defaults: "",
        params: &[
            i("width", "Width:", 1, 10000, 1, "fill border pixels with constant value"),
            f("value", "Value:", -1000000.0, 1000000.0, 0.0, 0.01, 2, "fill border pixels with constant value"),
        ],
    },
    ParamTable { command: "boxblur", defaults: "", params: &[i("radius", "Radius:", 0, 1000, 1, "simple box blur")] },
    ParamTable {
        command: "bricon",
        defaults: "",
        params: &[
            f("brightness", "Brightness:", 0.0, 1000.0, 0.0, 0.01, 2, "brightness and contrast adjustment"),
            f("contrast", "Contrast:", 0.0, 1000.0, 1.0, 0.01, 2, "brightness and contrast adjustment"),
        ],
    },
    ParamTable { command: "catsearch", defaults: "1", params: &[text("name", "Name:", "", false, "catalog search")] },
    ParamTable {
        command: "ccmapply",
        defaults: "",
        params: &[text(
            "m",
            "M:",
            "1.0000,1.0000,1.0000,1.0000,1.0000,1.0000,1.0000,1.0000,1.0000",
            false,
            "apply 3x3 color correction matrix",
        )],
    },
    ParamTable {
        command: "chandiff",
        defaults: "",
        params: &[
            i("ch1", "Ch1:", 0, 2, 0, "absolute difference between channels"),
            i("ch2", "Ch2:", 0, 2, 1, "absolute difference between channels"),
        ],
    },
    ParamTable {
        command: "chanratio",
        defaults: "",
        params: &[i("ch1", "Ch1:", 0, 2, 0, "ratio between channels"), i("ch2", "Ch2:", 0, 2, 1, "ratio between channels")],
    },
    ParamTable { command: "chanstats", defaults: "", params: &[] },
    ParamTable {
        command: "checkerboard",
        defaults: "",
        params: &[
            i("size", "Size:", 1, 255, 8, "fill with checkerboard pattern"),
            f("v0", "V0:", 0.0, 1000.0, 0.0, 0.01, 2, "fill with checkerboard pattern"),
            f("v1", "V1:", 0.0, 1000.0, 1.0, 0.01, 2, "fill with checkerboard pattern"),
        ],
    },
    ParamTable {
        command: "clampimg",
        defaults: "",
        params: &[
            f("lo", "Lo:", 0.0, 1.0, 0.0, 0.01, 2, "clamp pixel values to a range"),
            f("hi", "Hi:", 0.0, 1.0, 1.0, 0.01, 2, "clamp pixel values to a range"),
        ],
    },
    ParamTable { command: "clearroi", defaults: "", params: &[] },
    ParamTable {
        command: "clip",
        defaults: "",
        params: &[
            f("lo", "Lo:", 0.0, 1.0, 0.0, 0.01, 2, "clip pixel values to a range"),
            f("hi", "Hi:", 0.0, 1.0, 1.0, 0.01, 2, "clip pixel values to a range"),
        ],
    },
    ParamTable {
        command: "closing",
        defaults: "",
        params: &[i("radius", "Radius:", 0, 1000, 1, "morphological closing (dilation + erosion)")],
    },
    ParamTable {
        command: "colorbalance",
        defaults: "",
        params: &[
            f("r", "R:", 0.0, 1000.0, 1.0, 0.01, 2, "per-channel gain adjustment"),
            f("g", "G:", 0.0, 1000.0, 1.0, 0.01, 2, "per-channel gain adjustment"),
            f("b", "B:", 0.0, 1000.0, 1.0, 0.01, 2, "per-channel gain adjustment"),
        ],
    },
    ParamTable {
        command: "colortemp",
        defaults: "",
        params: &[f("temp", "Temp:", 1000.0, 40000.0, 6500.0, 0.01, 2, "adjust color temperature")],
    },
    ParamTable {
        command: "compare",
        defaults: "1",
        params: &[text("filename", "Filename:", "", false, "pixel-by-pixel comparison with a FITS file")],
    },
    ParamTable { command: "complement", defaults: "", params: &[] },
    ParamTable {
        command: "conesearch",
        defaults: "",
        params: &[
            text("cat", "Cat:", "", false, "cone search"),
            b("phot", "Phot:", false, "cone search"),
            text("obscode", "Obscode:", "", false, "cone search"),
            Param {
                key: "tag",
                label: "Tag:",
                kind: ParamKind::Choice { options: &[("on", "on"), ("off", "off")], default: "on" },
                tooltip: "cone search",
            },
            Param {
                key: "log",
                label: "Log:",
                kind: ParamKind::Choice { options: &[("on", "on"), ("off", "off")], default: "on" },
                tooltip: "cone search",
            },
            text("trix", "Trix:", "", false, "cone search"),
            text("out", "Out:", "", false, "cone search"),
        ],
    },
    ParamTable { command: "contraststretch", defaults: "", params: &[] },
    ParamTable {
        command: "convolve",
        defaults: "",
        params: &[
            text("kernel", "Kernel:", "1,1,1,1,1,1,1,1,1", false, "convolve with custom kernel"),
            i("size", "Size:", 1, 255, 3, "convolve with custom kernel"),
        ],
    },
    ParamTable {
        command: "correlation",
        defaults: "",
        params: &[
            i("ch1", "Ch1:", 0, 2, 0, "Pearson correlation between two channels"),
            i("ch2", "Ch2:", 0, 2, 1, "Pearson correlation between two channels"),
        ],
    },
    ParamTable {
        command: "countabove",
        defaults: "",
        params: &[f("threshold", "Threshold:", -1000.0, 1000.0, 0.5, 0.01, 2, "count pixels above threshold")],
    },
    ParamTable {
        command: "countrange",
        defaults: "",
        params: &[
            f("lo", "Lo:", 0.0, 1.0, 0.0, 0.01, 2, "count pixels within a value range"),
            f("hi", "Hi:", 0.0, 1.0, 1.0, 0.01, 2, "count pixels within a value range"),
        ],
    },
    ParamTable { command: "createdark", defaults: "", params: &[] },
    ParamTable { command: "createflat", defaults: "", params: &[] },
    ParamTable {
        command: "cropregion",
        defaults: "",
        params: &[
            i("x", "X:", 0, 100000, 0, "shift crop origin to image start"),
            i("y", "Y:", 0, 100000, 0, "shift crop origin to image start"),
            i("width", "Width:", 1, 10000, 1, "shift crop origin to image start"),
            i("height", "Height:", 1, 10000, 1, "shift crop origin to image start"),
        ],
    },
    ParamTable { command: "darksub", defaults: "1", params: &[text("filename", "Filename:", "", false, "dark frame subtraction")] },
    ParamTable {
        command: "decontaminate",
        defaults: "",
        params: &[f("strength", "Strength:", -10.0, 10.0, 0.5, 0.01, 2, "reduce color cast")],
    },
    ParamTable {
        command: "deskew",
        defaults: "",
        params: &[f("angle", "Angle:", -180.0, 180.0, 0.0, 0.01, 2, "correct rotational skew row by row")],
    },
    ParamTable {
        command: "detectcr",
        defaults: "",
        params: &[
            text("out", "Out:", "", false, "cosmic ray detection via median filter"),
            i("sigma", "Sigma:", 1, 20, 6, "cosmic ray detection via median filter"),
            i("iters", "Iters:", 0, 100, 3, "cosmic ray detection via median filter"),
        ],
    },
    ParamTable {
        command: "dilation",
        defaults: "",
        params: &[i("radius", "Radius:", 0, 1000, 1, "morphological dilation"), i("iters", "Iters:", 0, 100, 1, "morphological dilation")],
    },
    ParamTable { command: "dimensions", defaults: "", params: &[] },
    ParamTable {
        command: "emboss",
        defaults: "",
        params: &[f("angle", "Angle:", -180.0, 180.0, 45.0, 0.01, 2, "emboss effect with directional gradient")],
    },
    ParamTable {
        command: "erosion",
        defaults: "",
        params: &[i("radius", "Radius:", 0, 1000, 1, "morphological erosion"), i("iters", "Iters:", 0, 100, 1, "morphological erosion")],
    },
    ParamTable { command: "exp", defaults: "", params: &[] },
    ParamTable {
        command: "extractbackground",
        defaults: "",
        params: &[i("degree", "Degree:", 1, 3, 1, "extract and subtract background")],
    },
    ParamTable { command: "fillbg", defaults: "", params: &[i("radius", "Radius:", 0, 1000, 50, "subtract border-median background")] },
    ParamTable {
        command: "fillconst",
        defaults: "",
        params: &[f("value", "Value:", -1000000.0, 1000000.0, 0.0, 0.01, 2, "fill image with a constant value")],
    },
    ParamTable {
        command: "fillgradient",
        defaults: "",
        params: &[
            f("x0", "X0:", 0.0, 1000.0, 0.0, 0.01, 2, "fill image with a linear gradient"),
            f("y0", "Y0:", 0.0, 1000.0, 0.0, 0.01, 2, "fill image with a linear gradient"),
            f("x1", "X1:", 0.0, 1000.0, 1.0, 0.01, 2, "fill image with a linear gradient"),
            f("y1", "Y1:", 0.0, 1000.0, 1.0, 0.01, 2, "fill image with a linear gradient"),
        ],
    },
    ParamTable {
        command: "findcompstars",
        defaults: "1",
        params: &[
            text("star_name", "Star name:", "", false, "comparison stars"),
            Param {
                key: "catalog",
                label: "Catalog:",
                kind: ParamKind::Choice { options: &[("nomad", "nomad"), ("apass", "apass")], default: "nomad" },
                tooltip: "comparison stars",
            },
            text("dvmag", "Dvmag:", "", false, "comparison stars"),
            text("dbv", "Dbv:", "", false, "comparison stars"),
            text("emag", "Emag:", "", false, "comparison stars"),
            text("out", "Out:", "", false, "comparison stars"),
        ],
    },
    ParamTable {
        command: "fixcr",
        defaults: "",
        params: &[
            i("radius", "Radius:", 0, 1000, 2, "cosmic ray correction (replace with local median)"),
            f("sigma", "Sigma:", 0.0, 100.0, 5.0, 0.01, 2, "cosmic ray correction (replace with local median)"),
        ],
    },
    ParamTable {
        command: "flatcorrect",
        defaults: "1",
        params: &[text("filename", "Filename:", "", false, "flat-field correction (normalized division)")],
    },
    ParamTable {
        command: "flatvignette",
        defaults: "",
        params: &[f("strength", "Strength:", -10.0, 10.0, 1.0, 0.01, 2, "vignetting correction (cos^4 law)")],
    },
    ParamTable { command: "gammacorr", defaults: "", params: &[f("gamma", "Gamma:", 0.0, 10.0, 2.2, 0.01, 2, "gamma correction")] },
    ParamTable {
        command: "gradient",
        defaults: "",
        params: &[
            text("out", "Out:", "", false, "polynomial gradient model fitting and removal"),
            i("degree", "Degree:", 1, 3, 1, "polynomial gradient model fitting and removal"),
        ],
    },
    ParamTable {
        command: "grayscale",
        defaults: "",
        params: &[
            f("wr", "Wr:", 0.0, 1.0, 0.2126, 0.01, 2, "weighted RGB to grayscale"),
            f("wg", "Wg:", 0.0, 1.0, 0.7152, 0.01, 2, "weighted RGB to grayscale"),
            f("wb", "Wb:", 0.0, 1.0, 0.0722, 0.01, 2, "weighted RGB to grayscale"),
        ],
    },
    ParamTable { command: "greyworld", defaults: "", params: &[] },
    ParamTable { command: "histeq", defaults: "", params: &[] },
    ParamTable { command: "histmatch", defaults: "", params: &[] },
    ParamTable {
        command: "histogram",
        defaults: "",
        params: &[text("out", "Out:", "", false, "image histogram as SVG"), i("bins", "Bins:", 2, 4096, 256, "image histogram as SVG")],
    },
    ParamTable { command: "histspread", defaults: "", params: &[] },
    ParamTable {
        command: "hshift",
        defaults: "",
        params: &[
            i("shift", "Shift:", -10000, 10000, 0, "horizontal pixel shift"),
            f("fill", "Fill:", -1000000.0, 1000000.0, 0.0, 0.01, 2, "horizontal pixel shift"),
        ],
    },
    ParamTable {
        command: "hstretch",
        defaults: "",
        params: &[
            f("midpoint", "Midpoint:", 0.0, 1.0, 0.5, 0.01, 2, "histogram stretch"),
            f("stretch", "Stretch:", 0.0, 1000.0, 1.0, 0.01, 2, "histogram stretch"),
        ],
    },
    ParamTable {
        command: "huerotate",
        defaults: "",
        params: &[f("degrees", "Degrees:", -180.0, 180.0, 0.0, 0.01, 2, "rotate hue of color image")],
    },
    ParamTable {
        command: "imagearith",
        defaults: "1 2",
        params: &[text("operand", "Operand:", "", false, "pixel arithmetic with scalar or file")],
    },
    ParamTable { command: "imdiff", defaults: "1", params: &[] },
    ParamTable { command: "infcount", defaults: "", params: &[] },
    ParamTable { command: "laplacian", defaults: "", params: &[] },
    ParamTable {
        command: "levels",
        defaults: "",
        params: &[
            f("black", "Black:", 0.0, 1.0, 0.0, 0.01, 2, "black/white point and gamma adjustment"),
            f("white", "White:", 0.0, 1.0, 1.0, 0.01, 2, "black/white point and gamma adjustment"),
            f("gamma", "Gamma:", 0.0, 10.0, 1.0, 0.01, 2, "black/white point and gamma adjustment"),
        ],
    },
    ParamTable { command: "livestack", defaults: "1", params: &[text("filename", "Filename:", "", false, "live stack")] },
    ParamTable { command: "ln", defaults: "", params: &[] },
    ParamTable {
        command: "localcontrast",
        defaults: "",
        params: &[
            i("radius", "Radius:", 0, 1000, 10, "local contrast enhancement"),
            f("strength", "Strength:", -10.0, 10.0, 0.5, 0.01, 2, "local contrast enhancement"),
        ],
    },
    ParamTable { command: "logstretch", defaults: "", params: &[f("gamma", "Gamma:", 0.0, 10.0, 1.0, 0.01, 2, "logarithmic stretch")] },
    ParamTable {
        command: "luminosity",
        defaults: "",
        params: &[f("amount", "Amount:", 0.0, 10.0, 0.5, 0.01, 2, "luminosity enhancement with S-curve")],
    },
    ParamTable { command: "maskblur", defaults: "", params: &[f("sigma", "Sigma:", 0.0, 100.0, 1.0, 0.01, 2, "blur only masked regions")] },
    ParamTable {
        command: "masksmooth",
        defaults: "",
        params: &[f("sigma", "Sigma:", 0.0, 100.0, 2.0, 0.01, 2, "smooth mask edges with Gaussian")],
    },
    ParamTable {
        command: "matchhist",
        defaults: "-ref=image.fit",
        params: &[text("ref", "Ref:", "image.fit", false, "match histogram to reference image")],
    },
    ParamTable {
        command: "maximum",
        defaults: "",
        params: &[i("radius", "Radius:", 0, 1000, 1, "maximum filter (morphological dilation)")],
    },
    ParamTable { command: "maxproj", defaults: "", params: &[] },
    ParamTable { command: "mean", defaults: "", params: &[] },
    ParamTable { command: "medianfilter", defaults: "", params: &[i("radius", "Radius:", 0, 1000, 1, "median filter")] },
    ParamTable { command: "medianval", defaults: "", params: &[] },
    ParamTable {
        command: "midtones",
        defaults: "",
        params: &[f("midpoint", "Midpoint:", 0.0, 1.0, 0.5, 0.01, 2, "midtones transfer function")],
    },
    ParamTable {
        command: "minimum",
        defaults: "",
        params: &[i("radius", "Radius:", 0, 1000, 1, "minimum filter (morphological erosion)")],
    },
    ParamTable { command: "minproj", defaults: "", params: &[] },
    ParamTable {
        command: "morphogradient",
        defaults: "",
        params: &[i("radius", "Radius:", 0, 1000, 1, "morphological gradient (dilation - erosion)")],
    },
    ParamTable { command: "nancount", defaults: "", params: &[] },
    ParamTable { command: "nchannels", defaults: "", params: &[] },
    ParamTable {
        command: "normalize",
        defaults: "",
        params: &[Param {
            key: "method",
            label: "Method:",
            kind: ParamKind::Choice { options: &[("mean", "mean"), ("median", "median")], default: "mean" },
            tooltip: "normalize channel levels to match the first channel",
        }],
    },
    ParamTable {
        command: "offset_add",
        defaults: "",
        params: &[f("value", "Value:", -1000000.0, 1000000.0, 0.0, 0.01, 2, "add a constant to all pixels")],
    },
    ParamTable {
        command: "offsetsub",
        defaults: "1",
        params: &[text("filename", "Filename:", "", false, "offset/bias frame subtraction")],
    },
    ParamTable {
        command: "opening",
        defaults: "",
        params: &[i("radius", "Radius:", 0, 1000, 1, "morphological opening (erosion + dilation)")],
    },
    ParamTable {
        command: "pad",
        defaults: "",
        params: &[
            i("left", "Left:", 0, 10000, 0, "add padding around image"),
            i("right", "Right:", 0, 10000, 0, "add padding around image"),
            i("top", "Top:", 0, 10000, 0, "add padding around image"),
            i("bottom", "Bottom:", 0, 10000, 0, "add padding around image"),
            f("fill", "Fill:", -1000000.0, 1000000.0, 0.0, 0.01, 2, "add padding around image"),
        ],
    },
    ParamTable {
        command: "pctstretch",
        defaults: "",
        params: &[i("lo", "Lo:", 0, 255, 1, "stretch to percentile range"), i("hi", "Hi:", 0, 255, 99, "stretch to percentile range")],
    },
    ParamTable {
        command: "percentile",
        defaults: "",
        params: &[f("pct", "Pct:", 0.0, 1000.0, 50.0, 0.01, 2, "compute pixel value at given percentile")],
    },
    ParamTable {
        command: "pixelget",
        defaults: "",
        params: &[
            i("x", "X:", 0, 100000, 0, "get pixel value at coordinates"),
            i("y", "Y:", 0, 100000, 0, "get pixel value at coordinates"),
            i("channel", "Channel:", 0, 2, 2, "get pixel value at coordinates"),
        ],
    },
    ParamTable {
        command: "pixelset",
        defaults: "",
        params: &[
            i("x", "X:", 0, 100000, 0, "set pixel value at coordinates"),
            i("y", "Y:", 0, 100000, 0, "set pixel value at coordinates"),
            f("value", "Value:", -1000000.0, 1000000.0, 0.0, 0.01, 2, "set pixel value at coordinates"),
            i("channel", "Channel:", 0, 2, 2, "set pixel value at coordinates"),
        ],
    },
    ParamTable {
        command: "pixval",
        defaults: "1 2",
        params: &[
            text("x", "X:", "", false, "pixel value at (x, y) with WCS coordinates"),
            text("y", "Y:", "", false, "pixel value at (x, y) with WCS coordinates"),
        ],
    },
    ParamTable {
        command: "power",
        defaults: "",
        params: &[f("exponent", "Exponent:", 0.0, 1000.0, 2.0, 0.01, 2, "raise pixels to a given power")],
    },
    ParamTable { command: "powstretch", defaults: "", params: &[f("gamma", "Gamma:", 0.0, 10.0, 1.0, 0.01, 2, "power (gamma) stretch")] },
    ParamTable {
        command: "pseudocolor",
        defaults: "",
        params: &[text("scheme", "Scheme:", "viridis", false, "apply false color to grayscale")],
    },
    ParamTable {
        command: "radialgradient",
        defaults: "",
        params: &[
            f("cx", "Cx:", 0.0, 1.0, 0.5, 0.01, 2, "fill with radial gradient"),
            f("cy", "Cy:", 0.0, 1.0, 0.5, 0.01, 2, "fill with radial gradient"),
            f("v0", "V0:", 0.0, 1000.0, 1.0, 0.01, 2, "fill with radial gradient"),
            f("v1", "V1:", 0.0, 1000.0, 0.0, 0.01, 2, "fill with radial gradient"),
        ],
    },
    ParamTable { command: "range", defaults: "", params: &[] },
    ParamTable {
        command: "rank",
        defaults: "",
        params: &[
            i("radius", "Radius:", 0, 1000, 1, "rank-order filter"),
            f("rank", "Rank:", 0.0, 100.0, 50.0, 0.01, 2, "rank-order filter"),
        ],
    },
    ParamTable { command: "reciprocal", defaults: "", params: &[] },
    ParamTable {
        command: "regionsum",
        defaults: "",
        params: &[
            i("x0", "X0:", 0, 100000, 0, "sum pixel values in a rectangular region"),
            i("y0", "Y0:", 0, 100000, 0, "sum pixel values in a rectangular region"),
            i("x1", "X1:", 0, 100000, 10, "sum pixel values in a rectangular region"),
            i("y1", "Y1:", 0, 100000, 10, "sum pixel values in a rectangular region"),
        ],
    },
    ParamTable {
        command: "replace",
        defaults: "",
        params: &[
            f("old", "Old:", 0.0, 1000.0, 0.0, 0.01, 2, "replace pixel values within tolerance"),
            f("new", "New:", 0.0, 1000.0, 0.0, 0.01, 2, "replace pixel values within tolerance"),
            f("tol", "Tol:", 0.0, 1.0, 1e-06, 0.01, 2, "replace pixel values within tolerance"),
        ],
    },
    ParamTable {
        command: "replacenans",
        defaults: "",
        params: &[f("replacement", "Replacement:", 0.0, 1000.0, 0.0, 0.01, 2, "replace NaN/Inf pixels")],
    },
    ParamTable {
        command: "satmask",
        defaults: "",
        params: &[
            text("out", "Out:", "", false, "saturation mask generation"),
            i("sigma", "Sigma:", 1, 20, 3, "saturation mask generation"),
        ],
    },
    ParamTable {
        command: "scircle",
        defaults: "",
        params: &[f("strength", "Strength:", -10.0, 10.0, 0.5, 0.01, 2, "S-curve contrast enhancement")],
    },
    ParamTable {
        command: "seqrl",
        defaults: "1",
        params: &[
            text("sequencename", "Sequencename:", "", false, "sequence Richardson-Lucy"),
            text("loadpsf", "Loadpsf:", "", false, "sequence Richardson-Lucy"),
            text("alpha", "Alpha:", "", false, "sequence Richardson-Lucy"),
            text("iters", "Iters:", "", false, "sequence Richardson-Lucy"),
            text("stop", "Stop:", "", false, "sequence Richardson-Lucy"),
            text("gdstep", "Gdstep:", "", false, "sequence Richardson-Lucy"),
            b("tv", "Tv:", false, "sequence Richardson-Lucy"),
            b("fh", "Fh:", false, "sequence Richardson-Lucy"),
            b("mul", "Mul:", false, "sequence Richardson-Lucy"),
        ],
    },
    ParamTable {
        command: "seqsb",
        defaults: "1",
        params: &[
            text("sequencename", "Sequencename:", "", false, "sequence Split Bregman"),
            text("loadpsf", "Loadpsf:", "", false, "sequence Split Bregman"),
            text("alpha", "Alpha:", "", false, "sequence Split Bregman"),
            text("iters", "Iters:", "", false, "sequence Split Bregman"),
        ],
    },
    ParamTable {
        command: "seqwiener",
        defaults: "1",
        params: &[
            text("sequencename", "Sequencename:", "", false, "sequence Wiener"),
            text("loadpsf", "Loadpsf:", "", false, "sequence Wiener"),
            text("alpha", "Alpha:", "", false, "sequence Wiener"),
        ],
    },
    ParamTable {
        command: "setroi",
        defaults: "1 1 1 1",
        params: &[
            text("x", "X:", "", false, "set the Region of Interest"),
            text("y", "Y:", "", false, "set the Region of Interest"),
            text("w", "W:", "", false, "set the Region of Interest"),
            text("h", "H:", "", false, "set the Region of Interest"),
        ],
    },
    ParamTable {
        command: "sigmaclip",
        defaults: "",
        params: &[
            f("sigma", "Sigma:", 0.0, 100.0, 3.0, 0.01, 2, "iterative sigma clipping"),
            i("iters", "Iters:", 0, 100, 3, "iterative sigma clipping"),
        ],
    },
    ParamTable { command: "sobel", defaults: "", params: &[] },
    ParamTable { command: "sqrt", defaults: "", params: &[] },
    ParamTable { command: "square", defaults: "", params: &[] },
    ParamTable {
        command: "starlist",
        defaults: "",
        params: &[
            text("out", "Out:", "", false, "detect stars and export positions/magnitudes"),
            f("threshold", "Threshold:", 0.0, 100.0, 3.0, 0.01, 2, "detect stars and export positions/magnitudes"),
        ],
    },
    ParamTable {
        command: "starmask",
        defaults: "",
        params: &[
            f("sigma", "Sigma:", 0.0, 100.0, 3.0, 0.01, 2, "star mask generation"),
            i("radius", "Radius:", 0, 1000, 2, "star mask generation"),
        ],
    },
    ParamTable {
        command: "start_ls",
        defaults: "",
        params: &[
            text("dark", "Dark:", "", false, "start live stacking"),
            text("flat", "Flat:", "", false, "start live stacking"),
            b("rotate", "Rotate:", false, "start live stacking"),
            b("32bits", "32bits:", false, "start live stacking"),
        ],
    },
    ParamTable { command: "stddev", defaults: "", params: &[] },
    ParamTable { command: "stop_ls", defaults: "", params: &[] },
    ParamTable {
        command: "stretchhistogram",
        defaults: "",
        params: &[text("out", "Out:", "stretch_histogram.svg", false, "SVG histogram of pixel values")],
    },
    ParamTable { command: "sum", defaults: "", params: &[] },
    ParamTable {
        command: "swapchannels",
        defaults: "",
        params: &[i("ch1", "Ch1:", 0, 2, 0, "swap two color channels"), i("ch2", "Ch2:", 0, 2, 1, "swap two color channels")],
    },
    ParamTable { command: "trim", defaults: "", params: &[f("tol", "Tol:", 0.0, 1.0, 1e-06, 0.01, 2, "remove constant-value borders")] },
    ParamTable { command: "trixel", defaults: "", params: &[b("p", "P:", false, "HTM trixel")] },
    ParamTable { command: "unique", defaults: "", params: &[f("tol", "Tol:", 0.0, 1.0, 1e-06, 0.01, 2, "count distinct pixel values")] },
    ParamTable {
        command: "vshift",
        defaults: "",
        params: &[
            i("shift", "Shift:", -10000, 10000, 0, "vertical pixel shift"),
            f("fill", "Fill:", -1000000.0, 1000000.0, 0.0, 0.01, 2, "vertical pixel shift"),
        ],
    },
    ParamTable {
        command: "wcs_grid",
        defaults: "",
        params: &[
            text("out", "Out:", "", false, "WCS coordinate grid overlay as SVG"),
            text("step", "Step:", "", false, "WCS coordinate grid overlay as SVG"),
        ],
    },
    ParamTable { command: "wcsinfo", defaults: "", params: &[] },
    ParamTable { command: "zerocount", defaults: "", params: &[] },
    ParamTable {
        command: "addmax",
        defaults: "1",
        params: &[text("file", "File:", "1", false, "Keep the brightest pixel of the loaded image and another image")],
    },
    ParamTable {
        command: "addwcs",
        defaults: "",
        params: &[
            text("file", "File:", "", false, "File the command reads"),
            b("flip", "Flip:", false, "copy the solution of another file, or remove the solution of the image"),
        ],
    },
    ParamTable {
        command: "autoghs",
        defaults: "1 2",
        params: &[
            f(
                "amount",
                "Amount:",
                0.0,
                1000.0,
                2.0,
                0.01,
                3,
                "Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image",
            ),
            f(
                "b",
                "B:",
                0.0,
                1000.0,
                13.0,
                0.01,
                3,
                "Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image",
            ),
            Param {
                key: "clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image",
            },
            f(
                "hp",
                "HP:",
                0.0,
                1.0,
                0.699999988079071,
                0.01,
                3,
                "Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image",
            ),
            b("linked", "Linked:", false, "Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image"),
            f(
                "lp",
                "LP:",
                0.0,
                1000.0,
                0.0,
                0.01,
                3,
                "Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image",
            ),
            f(
                "shadows_clipping",
                "Shadows clipping:",
                0.0,
                1000.0,
                1.0,
                0.01,
                3,
                "Generalised hyperbolic stretch whose symmetry point comes from the statistics of the image",
            ),
        ],
    },
    ParamTable { command: "autostack", defaults: "1", params: &[text("project", "Project:", "1", false, "calibrate, register and stack")] },
    ParamTable {
        command: "autostretch",
        defaults: "",
        params: &[
            b("linked", "Linked:", false, "Automatic histogram stretch (STF method)"),
            f("shadows_clip", "Shadows clip:", -1000.0, 1000.0, -2.799999952316284, 0.01, 3, "Automatic histogram stretch (STF method)"),
            f("target_bg", "Target bg:", 0.0, 1.0, 0.25, 0.01, 3, "Automatic histogram stretch (STF method)"),
        ],
    },
    ParamTable {
        command: "bake_display_stretch",
        defaults: "",
        params: &[
            i("levels", "Levels:", 0, 33554430, 16777215, "Bake the display stretch into the pixels"),
            b("linked", "Linked:", false, "Bake the display stretch into the pixels"),
            b("no_black_clip", "No black clip:", false, "Leave the black point where the data has it"),
            f("sigma", "Sigma:", 0.0, 1000.0, 3.0, 0.01, 3, "Bake the display stretch into the pixels"),
            f("target", "Target:", 0.0, 1.0, 0.25, 0.01, 3, "Bake the display stretch into the pixels"),
        ],
    },
    ParamTable {
        command: "boxselect",
        defaults: "0 0 10 10",
        params: &[
            Param {
                key: "op",
                label: "Op:",
                kind: ParamKind::Choice { options: SELECT_OPS, default: "show" },
                tooltip: "Show, clear or set the selection used by stat, bg, entropy, crop, fill",
            },
            i("x", "X:", 0, 100000, 0, "Left edge of the selection, counted from the left"),
            i("y", "Y:", 0, 100000, 0, "Top edge of the selection, counted from the top"),
            i("w", "Width:", 1, 100000, 10, "Width of the selection in pixels"),
            i("h", "Height:", 1, 100000, 10, "Height of the selection in pixels"),
        ],
    },
    ParamTable {
        command: "calibrate",
        defaults: "1",
        params: &[
            b("all", "All:", false, "Apply the command to every frame of the sequence"),
            b("cfa", "Cfa:", false, "Calibrate a sequence with the preprocessing (bias, dark, flat, cosmetic correction)"),
            b(
                "equalize_cfa",
                "Equalize cfa:",
                false,
                "Calibrate a sequence with the preprocessing (bias, dark, flat, cosmetic correction)",
            ),
            b("fitseq", "Fitseq:", false, "Read or write the frames as a FITSEQ container"),
            b("fix_xtrans", "Fix xtrans:", false, "Calibrate a sequence with the preprocessing (bias, dark, flat, cosmetic correction)"),
            text("opt", "Opt:", "none", false, "Calibrate a sequence with the preprocessing (bias, dark, flat, cosmetic correction)"),
            text("prefix", "Prefix:", "pp_", false, "Calibrate a sequence with the preprocessing (bias, dark, flat, cosmetic correction)"),
            text("target", "Target:", "1", false, "Calibrate a sequence with the preprocessing (bias, dark, flat, cosmetic correction)"),
        ],
    },
    ParamTable {
        command: "calibrate_single",
        defaults: "1",
        params: &[
            b("all", "All:", false, "Apply the command to every frame of the sequence"),
            b("cfa", "Cfa:", false, "Calibrate one image with the preprocessing"),
            b("equalize_cfa", "Equalise CFA:", false, "Equalise the CFA channels before the calibration"),
            b("fitseq", "Fitseq:", false, "Read or write the frames as a FITSEQ container"),
            b("fix_xtrans", "Fix X-Trans:", false, "Correct the X-Trans grid of the sensor"),
            text("opt", "Opt:", "none", false, "Calibrate one image with the preprocessing"),
            text("prefix", "Prefix:", "pp_", false, "Prefix of the names of the frames the command writes"),
            text("target", "Target:", "1", false, "Calibrate one image with the preprocessing"),
        ],
    },
    ParamTable {
        command: "ccm",
        defaults: "1 0 0 0 1 0 0 0 1",
        params: &[
            f("m00", "M00:", -100.0, 100.0, 1.0, 0.01, 3, "Coefficient row 0, column 0 of the colour matrix"),
            f("m01", "M01:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 0, column 1 of the colour matrix"),
            f("m02", "M02:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 0, column 2 of the colour matrix"),
            f("m10", "M10:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 1, column 0 of the colour matrix"),
            f("m11", "M11:", -100.0, 100.0, 1.0, 0.01, 3, "Coefficient row 1, column 1 of the colour matrix"),
            f("m12", "M12:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 1, column 2 of the colour matrix"),
            f("m20", "M20:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 2, column 0 of the colour matrix"),
            f("m21", "M21:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 2, column 1 of the colour matrix"),
            f("m22", "M22:", -100.0, 100.0, 1.0, 0.01, 3, "Coefficient row 2, column 2 of the colour matrix"),
            f("power", "Power:", 0.0, 1000.0, 1.0, 0.01, 3, "Apply a 3x3 colour conversion matrix to an RGB image, then the power 1/gamma"),
        ],
    },
    ParamTable { command: "cd", defaults: "1", params: &[text("dir", "Directory:", "1", false, "Set the working directory")] },
    ParamTable { command: "close", defaults: "", params: &[] },
    ParamTable {
        command: "cosme",
        defaults: "1",
        params: &[
            b("cfa", "CFA image", false, "Correct the pixels, lines and columns listed in a defect file"),
            text("file", "Defect list:", "1.lst", false, "File of the defects (empty: the automatic hot and cold pixels)"),
            f("hot", "Hot sigma:", 0.0, 20.0, 3.0, 0.1, 2, "Automatic hot pixels above this many sigmas"),
            f("cold", "Cold sigma:", 0.0, 20.0, 3.0, 0.1, 2, "Automatic cold pixels below this many sigmas"),
        ],
    },
    ParamTable {
        command: "detect_streaks",
        defaults: "",
        params: &[
            b("bright", "Bright:", false, "the satellite trails of the frame, their photometry and the .streaks CSV"),
            i("length", "Length:", 0, 255, 0, "the satellite trails of the frame, their photometry and the .streaks CSV"),
        ],
    },
    ParamTable {
        command: "download_models",
        defaults: "",
        params: &[text(
            "dest",
            "Folder:",
            "",
            false,
            "download and install the Cosmic Clarity AI4 model archive into the models directory",
        )],
    },
    ParamTable {
        command: "eqcrop",
        defaults: "1 1 1 1",
        params: &[
            f("dec1", "Dec1:", 0.0, 1000.0, 1.0, 0.01, 3, "Declination of the first point, in degrees"),
            f("dec2", "Dec2:", 0.0, 1000.0, 1.0, 0.01, 3, "Declination of the second point, in degrees"),
            text("marginasec", "Margin (arcsec):", "", false, "Margin left around the result, in arc seconds"),
            text("marginpx", "Margin (px):", "", false, "Margin left around the result, in pixels"),
            i("minsize", "Minsize:", 0, 255, 0, "crop the rectangle the two equatorial corners describe"),
            f("ra1", "Ra1:", 0.0, 1000.0, 1.0, 0.01, 3, "Right ascension of the first point, in degrees"),
            f("ra2", "Ra2:", 0.0, 1000.0, 1.0, 0.01, 3, "Right ascension of the second point, in degrees"),
        ],
    },
    ParamTable {
        command: "extract",
        defaults: "1",
        params: &[i("planes", "Planes:", 0, 255, 1, "Save the NbPlans planes of the B3-spline wavelet transform as layer00 to layerNN")],
    },
    ParamTable {
        command: "extract_ha",
        defaults: "",
        params: &[b("upscale", "Upscale:", false, "Save the red (H-alpha) samples of a CFA image as Ha_<name> (half size)")],
    },
    ParamTable {
        command: "extract_haoiii",
        defaults: "",
        params: &[text(
            "resample",
            "Resample:",
            "none",
            false,
            "Save Ha_<name> (red samples) and OIII_<name> (green and scaled blue samples, interpolated at red sites) from a CFA image",
        )],
    },
    ParamTable {
        command: "fdiv",
        defaults: "1 2",
        params: &[
            text("file", "File:", "1", false, "File the command reads"),
            f("scalar", "Scalar:", 0.0, 1000.0, 2.0, 0.01, 3, "Divide the loaded image by an image and multiply by a scalar"),
        ],
    },
    ParamTable {
        command: "ffill",
        defaults: "1",
        params: &[
            text("area", "Area:", "", false, "Fill a rectangle and its point reflection through the centre with a value (ADU)"),
            i("level", "Level:", 0, 255, 1, "Fill a rectangle and its point reflection through the centre with a value (ADU)"),
        ],
    },
    ParamTable {
        command: "fill",
        defaults: "1",
        params: &[i("level", "Level:", 0, 255, 1, "Fill the image or an area with a value (0 to 65535)")],
    },
    ParamTable {
        command: "find_cosme",
        defaults: "1 2",
        params: &[
            b("cfa", "Cfa:", false, "Detect and correct cold and hot pixels (sigma factors of the average deviation)"),
            f(
                "cold",
                "Cold:",
                0.0,
                1000.0,
                1.0,
                0.01,
                3,
                "Detect and correct cold and hot pixels (sigma factors of the average deviation)",
            ),
            f("hot", "Hot:", 0.0, 1000.0, 2.0, 0.01, 3, "Detect and correct cold and hot pixels (sigma factors of the average deviation)"),
        ],
    },
    ParamTable {
        command: "find_cosme_cfa",
        defaults: "1 2",
        params: &[
            b("cfa", "Cfa:", true, "find_cosme on an undebayered CFA image (same-colour neighbours)"),
            f("cold", "Cold:", 0.0, 1000.0, 1.0, 0.01, 3, "find_cosme on an undebayered CFA image (same-colour neighbours)"),
            f("hot", "Hot:", 0.0, 1000.0, 2.0, 0.01, 3, "find_cosme on an undebayered CFA image (same-colour neighbours)"),
        ],
    },
    ParamTable {
        command: "find_hot",
        defaults: "1 2 3",
        params: &[
            f("cold", "Cold:", 0.0, 1000.0, 2.0, 0.01, 3, "Write the list of cold and hot pixels of a mono master dark to filename.lst"),
            text("file", "File:", "1", false, "File the command reads"),
            f("hot", "Hot:", 0.0, 1000.0, 3.0, 0.01, 3, "Write the list of cold and hot pixels of a mono master dark to filename.lst"),
        ],
    },
    ParamTable {
        command: "fixbanding",
        defaults: "1 2",
        params: &[
            f(
                "amount",
                "Amount:",
                0.0,
                1000.0,
                1.0,
                0.01,
                3,
                "each row is offset by its median below the background, highlights protected",
            ),
            f("sigma", "Sigma:", 0.0, 1000.0, 2.0, 0.01, 3, "each row is offset by its median below the background, highlights protected"),
            b("vertical", "Vertical:", false, "each row is offset by its median below the background, highlights protected"),
        ],
    },
    ParamTable {
        command: "fmedian",
        defaults: "3 0.5",
        params: &[
            f(
                "amount",
                "Amount:",
                0.0,
                1.0,
                0.5,
                0.01,
                3,
                "Median filter of size ksize x ksize (odd, 3 to 15) blended with the image by modulation",
            ),
            i("ksize", "Ksize:", 0, 255, 3, "Median filter of size ksize x ksize (odd, 3 to 15) blended with the image by modulation"),
        ],
    },
    ParamTable { command: "fmul", defaults: "1", params: &[f("factor", "Factor:", 0.0, 1000.0, 1.0, 0.01, 3, "Multiply by a constant")] },
    ParamTable { command: "get", defaults: "", params: &[text("words", "Words:", "", true, "Print preferences by their Engine names")] },
    ParamTable { command: "getref", defaults: "", params: &[text("words", "Words:", "", true, "Print the reference image of a sequence")] },
    ParamTable {
        command: "ght",
        defaults: "-D=1",
        params: &[
            f("b", "B:", 0.0, 15.0, 0.0, 0.01, 2, "Strength of the local stretch (B of the generalised hyperbolic stretch)"),
            f("bp", "BP:", 0.0, 1.0, 0.0, 0.01, 3, "Black point, read by the linear stretch only"),
            Param {
                key: "channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "How the out-of-range values of the three channels are brought back",
            },
            Param {
                key: "colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "How the stretch is spread over the colour of a pixel",
            },
            f(
                "d",
                "D:",
                0.01,
                10.0,
                1.718281865119934,
                0.01,
                3,
                "Stretch factor (D of the generalised hyperbolic stretch; the command maps D through expm1)",
            ),
            f("hp", "HP:", 0.0, 1.0, 1.0, 0.01, 3, "Highlight protection: the upper end of the range the stretch keeps"),
            f("lp", "LP:", 0.0, 1.0, 0.0, 0.01, 3, "Shadow clipping: the lower end of the range the stretch keeps"),
            f("sp", "SP:", 0.0, 1.0, 0.0, 0.01, 3, "Symmetry point: where the stretch pivots between shadows and highlights"),
            Param {
                key: "stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "PayneNormal" },
                tooltip: "Form of the generalised hyperbolic curve",
            },
        ],
    },
    ParamTable { command: "grey_flat", defaults: "", params: &[] },
    ParamTable {
        command: "help",
        defaults: "",
        params: &[text("command", "Command:", "", false, "Print the usage of every command, or of the one the line names")],
    },
    ParamTable { command: "hide_mask", defaults: "", params: &[] },
    ParamTable { command: "history", defaults: "", params: &[] },
    ParamTable { command: "iadd", defaults: "1", params: &[text("file", "File:", "1", false, "Add an image to the loaded image")] },
    ParamTable { command: "idiv", defaults: "1", params: &[text("file", "File:", "1", false, "Divide the loaded image by an image")] },
    ParamTable { command: "imul", defaults: "1", params: &[text("file", "File:", "1", false, "Multiply the loaded image by an image")] },
    ParamTable { command: "info", defaults: "", params: &[] },
    ParamTable { command: "invert_mask", defaults: "", params: &[] },
    ParamTable {
        command: "invght",
        defaults: "-D=1",
        params: &[
            f("b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "Inverse GHS"),
            f("bp", "BP:", 0.0, 1000.0, 0.0, 0.01, 3, "Inverse GHS"),
            Param {
                key: "channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "Inverse GHS",
            },
            Param {
                key: "colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "Inverse GHS",
            },
            f("d", "D:", 0.0, 1000.0, 1.718281865119934, 0.01, 3, "Inverse GHS"),
            f("hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "Inverse GHS"),
            f("lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "Inverse GHS"),
            f("sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "Inverse GHS"),
            Param {
                key: "stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "PayneInverse" },
                tooltip: "Inverse GHS",
            },
        ],
    },
    ParamTable {
        command: "invmodasinh",
        defaults: "-D=1",
        params: &[
            f("b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "Inverse modified arcsinh"),
            f("bp", "BP:", 0.0, 1000.0, 0.0, 0.01, 3, "Inverse modified arcsinh"),
            Param {
                key: "channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "Inverse modified arcsinh",
            },
            Param {
                key: "colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "Inverse modified arcsinh",
            },
            f("d", "D:", 0.0, 1000.0, 1.718281865119934, 0.01, 3, "Inverse modified arcsinh"),
            f("hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "Inverse modified arcsinh"),
            f("lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "Inverse modified arcsinh"),
            f("sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "Inverse modified arcsinh"),
            Param {
                key: "stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "InvAsinh" },
                tooltip: "Inverse modified arcsinh",
            },
        ],
    },
    ParamTable {
        command: "invmtf",
        defaults: "0.1 0.5 0.9",
        params: &[
            Param {
                key: "channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            f("highlights", "Highlights:", 0.0, 1.0, 0.8999999761581421, 0.01, 3, "Inverse midtones transfer function"),
            f("midtones", "Midtones:", 0.0, 1.0, 0.5, 0.01, 3, "Inverse midtones transfer function"),
            f("shadows", "Shadows:", 0.0, 1.0, 0.10000000149011612, 0.01, 3, "Inverse midtones transfer function"),
        ],
    },
    ParamTable { command: "isub", defaults: "1", params: &[text("file", "File:", "1", false, "Subtract an image from the loaded image")] },
    ParamTable {
        command: "light_curve",
        defaults: "1 2 3",
        params: &[text("words", "Words:", "1,2,3", true, "the light curve of a variable star and its comparison stars (LC-001)")],
    },
    ParamTable {
        command: "limit",
        defaults: "-clip",
        params: &[text("method", "Method:", "clip", false, "Bring out-of-range float pixels back into [0, 1] by clipping or rescaling")],
    },
    ParamTable {
        command: "linear_match",
        defaults: "1 2",
        params: &[
            text(
                "high",
                "High:",
                "",
                false,
                "Match a file to the median and MAD of a reference (script form), or fit the loaded image to a reference over a pixel range",
            ),
            text(
                "low",
                "Low:",
                "",
                false,
                "Match a file to the median and MAD of a reference (script form), or fit the loaded image to a reference over a pixel range",
            ),
            text(
                "out",
                "Output:",
                "",
                false,
                "Match a file to the median and MAD of a reference (script form), or fit the loaded image to a reference over a pixel range",
            ),
            text(
                "reference",
                "Reference:",
                "1",
                false,
                "Match a file to the median and MAD of a reference (script form), or fit the loaded image to a reference over a pixel range",
            ),
            text(
                "target",
                "Target:",
                "2",
                false,
                "Match a file to the median and MAD of a reference (script form), or fit the loaded image to a reference over a pixel range",
            ),
        ],
    },
    ParamTable {
        command: "link",
        defaults: "1",
        params: &[
            b("date", "Sort by date:", false, "Order the frames by DATE-OBS instead of by name"),
            b("fitseq", "Fitseq:", false, "Write the FITS files into one FITSEQ container"),
            text("name", "Name:", "1", false, "Name of the sequence to create"),
            b("ser", "Ser:", false, "Open the SER or AVI capture of the folder as a sequence"),
            i("start", "Start:", 0, 255, 1, "First index of the sequence"),
            text("out", "Folder:", "", false, "Directory of the sequence (empty: the working directory)"),
        ],
    },
    ParamTable {
        command: "import",
        defaults: "capture",
        params: &[
            text("name", "Sequence:", "capture", false, "Name of the sequence to create"),
            text("from", "Capture file:", "", false, "SER or AVI file (empty: the only capture of the working directory)"),
            Param {
                key: "bayer",
                label: "Bayer pattern:",
                kind: ParamKind::Choice {
                    options: &[
                        ("auto", "Automatic"),
                        ("none", "None"),
                        ("rggb", "RGGB"),
                        ("bggr", "BGGR"),
                        ("gbrg", "GBRG"),
                        ("grbg", "GRBG"),
                    ],
                    default: "auto",
                },
                tooltip: "Pattern of a single plane colour capture; the demosaicing stays in the stacking stage",
            },
        ],
    },
    ParamTable {
        command: "linstretch",
        defaults: "-BP=0.1",
        params: &[
            f("b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "Linear black-point stretch"),
            f("bp", "BP:", 0.0, 1.0, 0.10000000149011612, 0.01, 3, "Linear black-point stretch"),
            Param {
                key: "channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "Linear black-point stretch",
            },
            Param {
                key: "colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "Linear black-point stretch",
            },
            f("d", "D:", 0.0, 1000.0, 0.0, 0.01, 3, "Linear black-point stretch"),
            f("hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "Linear black-point stretch"),
            f("lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "Linear black-point stretch"),
            f("sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "Linear black-point stretch"),
            Param {
                key: "stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "Linear" },
                tooltip: "Linear black-point stretch",
            },
        ],
    },
    ParamTable {
        command: "load",
        defaults: "1",
        params: &[text("path", "File:", "1", false, "Load an image (FITS, XISF, TIFF, PNG, JPEG, camera RAW)")],
    },
    ParamTable { command: "log", defaults: "", params: &[] },
    ParamTable { command: "ls", defaults: "", params: &[text("path", "File:", "", false, "List the images and sequences of a directory")] },
    ParamTable {
        command: "mask_bitpix",
        defaults: "16",
        params: &[i("bitpix", "Bitpix:", 0, 255, 16, "Change the storage depth of the mask to 8, 16 or 32 bits")],
    },
    ParamTable {
        command: "mask_blur",
        defaults: "-r=10",
        params: &[f("r", "Radius:", 0.0, 1000.0, 10.0, 0.01, 3, "Gaussian blur of the mask")],
    },
    ParamTable {
        command: "mask_feather",
        defaults: "-dist=10",
        params: &[
            f("dist", "Dist:", 0.0, 1000.0, 10.0, 0.01, 3, "Feather the mask boundary inwards, outwards or on both sides"),
            text("mode", "Mode:", "outer", false, "Feather the mask boundary inwards, outwards or on both sides"),
        ],
    },
    ParamTable {
        command: "mask_fmul",
        defaults: "1",
        params: &[f("factor", "Factor:", 0.0, 1000.0, 1.0, 0.01, 3, "Multiply every mask weight by a factor")],
    },
    ParamTable {
        command: "mask_from_channel",
        defaults: "-channel=0",
        params: &[
            b("autostretch", "Autostretch:", false, "Stretch the preview the way the automatic stretch does"),
            text("bitdepth", "Bit depth:", "", false, "Bit depth of the file the command writes"),
            i("channel", "Channel:", 0, 255, 0, "Index of the channel the command reads"),
            text("filename", "Filename:", "", false, "File the command reads or writes"),
            b("invert", "Invert:", false, "Build the mask from one channel of the image or of another file"),
        ],
    },
    ParamTable {
        command: "mask_from_color",
        defaults: "-cr=0.5 -cg=0.5 -cb=0.5 -tol=0.1",
        params: &[
            text("bitdepth", "Bitdepth:", "", false, "Select the pixels of a colour range (chromaticity plus luminance) into the mask"),
            f("cb", "Cb:", 0.0, 1.0, 0.5, 0.01, 3, "Select the pixels of a colour range (chromaticity plus luminance) into the mask"),
            f("cg", "Cg:", 0.0, 1.0, 0.5, 0.01, 3, "Select the pixels of a colour range (chromaticity plus luminance) into the mask"),
            f("cr", "Cr:", 0.0, 1.0, 0.5, 0.01, 3, "Select the pixels of a colour range (chromaticity plus luminance) into the mask"),
            i("fr", "Amount:", 0, 255, 0, "Select the pixels of a colour range (chromaticity plus luminance) into the mask"),
            b("invert", "Invert:", false, "Select the pixels of a colour range (chromaticity plus luminance) into the mask"),
            f(
                "lum_max",
                "Lum max:",
                0.0,
                1000.0,
                1.0,
                0.01,
                3,
                "Select the pixels of a colour range (chromaticity plus luminance) into the mask",
            ),
            f(
                "lum_min",
                "Lum min:",
                0.0,
                1000.0,
                0.0,
                0.01,
                3,
                "Select the pixels of a colour range (chromaticity plus luminance) into the mask",
            ),
            f(
                "tol",
                "Tol:",
                0.0,
                1.0,
                0.10000000149011612,
                0.01,
                3,
                "Select the pixels of a colour range (chromaticity plus luminance) into the mask",
            ),
        ],
    },
    ParamTable { command: "mask_from_gradient", defaults: "", params: &[] },
    ParamTable {
        command: "mask_from_lum",
        defaults: "",
        params: &[
            b("autostretch", "Autostretch:", false, "Stretch the preview the way the automatic stretch does"),
            text("bitdepth", "Bit depth:", "", false, "Bit depth of the file the command writes"),
            text("bw", "Bw:", "", false, "Build the mask from the weighted luminance of the image"),
            b("even", "Even:", false, "Build the mask from the weighted luminance of the image"),
            text("filename", "Filename:", "", false, "File the command reads or writes"),
            text("gw", "Gw:", "", false, "Build the mask from the weighted luminance of the image"),
            b("human", "Human:", false, "Build the mask from the weighted luminance of the image"),
            b("invert", "Invert:", false, "Build the mask from the weighted luminance of the image"),
            text("rw", "Rw:", "", false, "Build the mask from the weighted luminance of the image"),
        ],
    },
    ParamTable {
        command: "mask_from_stars",
        defaults: "0 -r=3",
        params: &[
            text("bitdepth", "Bit depth:", "", false, "Bit depth of the file the command writes"),
            i("channel", "Channel:", 0, 255, 0, "Index of the channel the command reads"),
            f("feather", "Feather:", 0.0, 1000.0, 0.0, 0.01, 3, "Fill a disc of r times the FWHM on every detected star"),
            b("invert", "Invert:", false, "Fill a disc of r times the FWHM on every detected star"),
            f("r", "Radius:", 0.0, 1000.0, 3.0, 0.01, 3, "Fill a disc of r times the FWHM on every detected star"),
        ],
    },
    ParamTable { command: "mask_invert", defaults: "", params: &[] },
    ParamTable {
        command: "mask_select",
        defaults: "1",
        params: &[text("name", "Name:", "1", false, "pick a saved mask as the current mask")],
    },
    ParamTable {
        command: "mask_shapes",
        defaults: "",
        params: &[
            f(
                "blur",
                "Blur:",
                0.0,
                1000.0,
                0.0,
                0.01,
                3,
                "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            ),
            f(
                "colorfuzz",
                "Colorfuzz:",
                0.0,
                1000.0,
                0.0,
                0.01,
                3,
                "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            ),
            f(
                "fuzz",
                "Fuzz:",
                0.0,
                1000.0,
                0.0,
                0.01,
                3,
                "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            ),
            f(
                "hi",
                "High:",
                0.0,
                1000.0,
                1.0,
                0.01,
                3,
                "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            ),
            b("invert", "Invert:", false, "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference"),
            b(
                "invrange",
                "Invrange:",
                false,
                "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            ),
            f(
                "lo",
                "Low:",
                0.0,
                1000.0,
                0.0,
                0.01,
                3,
                "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            ),
            b("screen", "Screen:", false, "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference"),
            f(
                "smooth",
                "Smooth:",
                0.0,
                1000.0,
                3.0,
                0.01,
                3,
                "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            ),
            text(
                "type",
                "Type:",
                "",
                false,
                "rasterize the drawn shapes (polygons, ellipses) to a mask with the edge blur of the reference",
            ),
        ],
    },
    ParamTable {
        command: "mask_store",
        defaults: "1",
        params: &[text("name", "Name:", "1", false, ":addMask: save the current mask under a name")],
    },
    ParamTable {
        command: "mask_threshold",
        defaults: "",
        params: &[
            text("fr", "Amount:", "", false, "Keep the mask weights inside a range, optionally feathered"),
            text("hi", "High:", "", false, "Keep the mask weights inside a range, optionally feathered"),
            text("lo", "Low:", "", false, "Keep the mask weights inside a range, optionally feathered"),
        ],
    },
    ParamTable { command: "masks", defaults: "", params: &[] },
    ParamTable {
        command: "merge",
        defaults: "1 2 3",
        params: &[
            text("out", "Output:", "3", false, "Name of the frame, of the sequence or of the file the command writes"),
            text("seqs", "Sequences:", "1,2", true, "Sequences the command reads"),
        ],
    },
    ParamTable {
        command: "merge_cfa",
        defaults: "image.fit image.fit image.fit image.fit RGGB",
        params: &[
            text(
                "files",
                "Files:",
                "image.fit,image.fit,image.fit,image.fit",
                true,
                "Rebuild a Bayer mosaic from four sub-images (the inverse of split_cfa); the result becomes the loaded image",
            ),
            Param {
                key: "pattern",
                label: "Pattern:",
                kind: ParamKind::Choice {
                    options: &[("RGGB", "RGGB"), ("BGGR", "BGGR"), ("GBRG", "GBRG"), ("GRBG", "GRBG")],
                    default: "RGGB",
                },
                tooltip: "Rebuild a Bayer mosaic from four sub-images (the inverse of split_cfa); the result becomes the loaded image",
            },
        ],
    },
    ParamTable {
        command: "mirror",
        defaults: "-axis=x",
        params: &[
            Param {
                key: "axis",
                label: "Axis",
                kind: ParamKind::Choice {
                    options: &[("x", "Horizontal axis (top/bottom)"), ("y", "Vertical axis (left/right)")],
                    default: "x",
                },
                tooltip: "Which axis the image is mirrored about",
            },
            b("bottomup", "Bottom-up fix", false, "Do nothing when the data is already bottom-up"),
        ],
    },
    ParamTable {
        command: "mirrorx_single",
        defaults: "1",
        params: &[text("file", "File:", "1", false, "Mirror a FITS file in place to bottom-up row order unless it is already bottom-up")],
    },
    ParamTable {
        command: "modasinh",
        defaults: "-D=1",
        params: &[
            f("b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "Modified arcsinh stretch"),
            f("bp", "BP:", 0.0, 1000.0, 0.0, 0.01, 3, "Modified arcsinh stretch"),
            Param {
                key: "channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "Modified arcsinh stretch",
            },
            Param {
                key: "colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "Modified arcsinh stretch",
            },
            f("d", "D:", 0.0, 1000.0, 1.718281865119934, 0.01, 3, "Modified arcsinh stretch"),
            f("hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "Modified arcsinh stretch"),
            f("lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "Modified arcsinh stretch"),
            f("sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "Modified arcsinh stretch"),
            Param {
                key: "stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "Asinh" },
                tooltip: "Modified arcsinh stretch",
            },
        ],
    },
    ParamTable {
        command: "neg",
        defaults: "-mode=subtractive",
        params: &[Param {
            key: "mode",
            label: "Mode",
            kind: ParamKind::Choice {
                options: &[("Subtractive", "Negative 1 - x"), ("Sign", "Algebraic -x"), ("Maximum", "Frame maximum max - x")],
                default: "Subtractive",
            },
            tooltip: "Polarity model; the default is the photographic negative of the house dialog",
        }],
    },
    // TStar ConversionDialog: the files, the output directory, the format and the bit depth, and
    // the debayering of the frames of a colour camera.
    ParamTable {
        command: "convert_raw_fits",
        defaults: "",
        params: &[
            text("files", "Input Files:", "", true, "One file per line"),
            text("outdir", "Output Directory:", "", false, "Empty: next to the input files"),
            Param {
                key: "format",
                label: "Output Format:",
                kind: ParamKind::Choice { options: &[("fits", "FITS"), ("xisf", "XISF"), ("tiff", "TIFF")], default: "fits" },
                tooltip: "",
            },
            Param {
                key: "bits",
                label: "Bit Depth:",
                kind: ParamKind::IntChoice { options: &[(16, "16-bit"), (32, "32-bit float")], default: 32 },
                tooltip: "",
            },
            b("debayer", "Apply debayering (for color cameras)", true, ""),
        ],
    },
    ParamTable {
        command: "newproject",
        defaults: "-mode=image -width=1000 -height=1000 -channels=3",
        params: &[
            i("width", "Width", 1, 200000, 1000, "Blank image: the number of columns"),
            i("height", "Height", 1, 200000, 1000, "Blank image: the number of rows"),
            i("channels", "Channels", 1, 3, 3, "Blank image: one, or three for RGB"),
            text("path", "File:", "", false, "Name of the new image; the folder of a project when the mode says so"),
        ],
    },
    ParamTable {
        command: "nozero",
        defaults: "1",
        params: &[
            i("level", "Level:", 0, 255, 1, "Replace null (and negative) values by level"),
            b("tss", "Tss:", false, "Replace null (and negative) values by level"),
            f("value", "Value:", 0.0, 1000.0, 1.0, 0.01, 3, "Replace null (and negative) values by level"),
        ],
    },
    ParamTable { command: "offset", defaults: "1", params: &[i("adu", "Value:", 0, 255, 1, "Add a constant (ADU)")] },
    ParamTable {
        command: "pm",
        defaults: "1",
        params: &[
            text(
                "expression",
                "Expression:",
                "1",
                true,
                "Current image channels: r, g, b. Constants: pi, e. Cross-image references: I1..I10 (or I1.r / I1.g / I1.b), and the \
                 dollar names of the external files. Targets: R = ...; G = ...; B = ...",
            ),
            b("rescale", "Rescale result (maps min--max to 0--1)", false, ""),
        ],
    },
    ParamTable { command: "remove_mask", defaults: "", params: &[] },
    ParamTable { command: "remove_pedestal", defaults: "", params: &[] },
    ParamTable { command: "requires", defaults: "1", params: &[text("version", "Version:", "1", false, "Script version gate")] },
    ParamTable {
        command: "rotate",
        defaults: "90",
        params: &[
            Param {
                key: "turn",
                label: "Exact turn",
                kind: ParamKind::Choice {
                    options: &[
                        ("", "Free angle"),
                        ("cw", "90 degrees clockwise"),
                        ("ccw", "90 degrees counter-clockwise"),
                        ("180", "180 degrees"),
                    ],
                    default: "",
                },
                tooltip: "A quarter or half turn is lossless and keeps the WCS; free angles interpolate",
            },
            b("clamp", "Clamp:", true, "Rotate by any angle (Lanczos-4, cropped to the source frame)"),
            b("crop", "Crop:", true, "Rotate by any angle (Lanczos-4, cropped to the source frame)"),
            f("degrees", "Degrees:", 0.0, 1000.0, 90.0, 0.01, 3, "Free rotation angle, in degrees"),
            Param {
                key: "interp",
                label: "Interp:",
                kind: ParamKind::Choice {
                    options: &[
                        ("nearest", "nearest"),
                        ("linear", "linear"),
                        ("cubic", "cubic"),
                        ("area", "area"),
                        ("lanczos4", "lanczos4"),
                        ("none", "none"),
                    ],
                    default: "nearest",
                },
                tooltip: "Rotate by any angle (Lanczos-4, cropped to the source frame)",
            },
        ],
    },
    ParamTable {
        command: "save",
        defaults: "1",
        params: &[
            b("chksum", "Checksum:", false, "Write the FITS checksum of the data and of the header"),
            text("path", "File:", "1", false, "File the command reads or writes"),
        ],
    },
    ParamTable { command: "savebmp", defaults: "1", params: &[text("path", "File:", "1", false, "File the command reads or writes")] },
    ParamTable {
        command: "savejpg",
        defaults: "1",
        params: &[
            text("path", "File:", "1", false, "File the command reads or writes"),
            i("quality", "Quality:", 0, 255, 100, "Save as JPEG (quality 10..100, default 100)"),
            text("raw_quality", "Raw quality:", "", false, "Quality kept when a raw frame is written"),
        ],
    },
    ParamTable {
        command: "savejxl",
        defaults: "1",
        params: &[
            i("effort", "Effort:", 0, 255, 7, "Effort of the encoder: higher is slower and leaves a smaller file"),
            b("force_8bit", "Force 8-bit:", false, "Write the frame as 8-bit even when it holds more"),
            text("path", "File:", "1", false, "File the command reads or writes"),
            f("quality", "Quality:", 0.0, 1000.0, 94.0, 0.01, 3, "save the image as a JPEG XL picture (quality, effort, 8 bits)"),
        ],
    },
    ParamTable {
        command: "savepng",
        defaults: "1",
        params: &[text("path", "File:", "1", false, "Save as PNG (16-bit unless the source was 8-bit)")],
    },
    ParamTable {
        command: "savepnm",
        defaults: "1",
        params: &[text("path", "File:", "1", false, "Save as 16-bit NetPBM (PGM mono, PPM colour)")],
    },
    ParamTable {
        command: "savetif",
        defaults: "1",
        params: &[
            b("astro", "Astro:", false, "Save as 16-bit TIFF"),
            b("deflate", "Deflate:", false, "Write the file with the deflate compression"),
            text("path", "File:", "1", false, "File the command reads or writes"),
        ],
    },
    ParamTable {
        command: "savetif32",
        defaults: "1",
        params: &[
            b("astro", "Astro:", false, "Save as 32-bit float TIFF"),
            b("deflate", "Deflate:", false, "Write the file with the deflate compression"),
            text("path", "File:", "1", false, "File the command reads or writes"),
        ],
    },
    ParamTable {
        command: "savetif8",
        defaults: "1",
        params: &[
            b("astro", "Astro:", false, "Save as 8-bit TIFF"),
            b("deflate", "Deflate:", false, "Write the file with the deflate compression"),
            text("path", "File:", "1", false, "File the command reads or writes"),
        ],
    },
    ParamTable {
        command: "savexisf",
        defaults: "1",
        params: &[
            Param {
                key: "codec",
                label: "Codec:",
                kind: ParamKind::Choice { options: &[("zlib", "zlib"), ("lz4", "lz4"), ("none", "none")], default: "none" },
                tooltip: "Save as XISF",
            },
            Param {
                key: "format",
                label: "Format:",
                kind: ParamKind::Choice {
                    options: &[("8", "8"), ("16", "16"), ("32", "32"), ("32f", "32f"), ("64f", "64f")],
                    default: "32f",
                },
                tooltip: "Save as XISF",
            },
            text("path", "File:", "1", false, "Save as XISF"),
            b("shuffle", "Shuffle:", false, "Save as XISF"),
        ],
    },
    ParamTable {
        command: "select",
        defaults: "1 2 3",
        params: &[
            i("from", "From:", 1, 100000, 2, "Position or keyword the command starts from"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
            i("to", "To:", 1, 100000, 3, "Position or keyword the command ends at"),
        ],
    },
    ParamTable {
        command: "seqatrous",
        defaults: "1 2 3",
        params: &[
            b(
                "anscombe",
                "Anscombe:",
                false,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            text(
                "coef",
                "Coef:",
                "",
                false,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            b(
                "denoise",
                "Denoise:",
                false,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            text(
                "f",
                "F:",
                "",
                false,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            f(
                "k",
                "K:",
                0.0,
                1000.0,
                3.0,
                0.01,
                3,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            i(
                "kind",
                "Kind:",
                0,
                255,
                3,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            i(
                "layers",
                "Layers:",
                1,
                20,
                2,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            i(
                "method",
                "Method:",
                0,
                255,
                1,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            b(
                "perband",
                "Perband:",
                false,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            text(
                "prefix",
                "Prefix:",
                "wv_",
                false,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            text(
                "seq",
                "Sequence:",
                "1",
                false,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
            b(
                "soft",
                "Soft:",
                true,
                "the same transform and denoising on every selected frame of the sequence, written with the wv_ prefix",
            ),
        ],
    },
    ParamTable {
        command: "seqccm",
        defaults: "lights_ 1 0 0 0 1 0 0 0 1",
        params: &[
            f("m00", "M00:", -100.0, 100.0, 1.0, 0.01, 3, "Coefficient row 0, column 0 of the colour matrix"),
            f("m01", "M01:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 0, column 1 of the colour matrix"),
            f("m02", "M02:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 0, column 2 of the colour matrix"),
            f("m10", "M10:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 1, column 0 of the colour matrix"),
            f("m11", "M11:", -100.0, 100.0, 1.0, 0.01, 3, "Coefficient row 1, column 1 of the colour matrix"),
            f("m12", "M12:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 1, column 2 of the colour matrix"),
            f("m20", "M20:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 2, column 0 of the colour matrix"),
            f("m21", "M21:", -100.0, 100.0, 0.0, 0.01, 3, "Coefficient row 2, column 1 of the colour matrix"),
            f("m22", "M22:", -100.0, 100.0, 1.0, 0.01, 3, "Coefficient row 2, column 2 of the colour matrix"),
            f(
                "ccm.power",
                "Power:",
                0.0,
                1000.0,
                1.0,
                0.01,
                3,
                "Apply a colour conversion matrix to every selected image of an RGB sequence (prefix ccm_)",
            ),
            text(
                "prefix",
                "Prefix:",
                "ccm_",
                false,
                "Apply a colour conversion matrix to every selected image of an RGB sequence (prefix ccm_)",
            ),
            text(
                "seq",
                "Sequence:",
                "lights_",
                false,
                "Apply a colour conversion matrix to every selected image of an RGB sequence (prefix ccm_)",
            ),
        ],
    },
    ParamTable {
        command: "seqclean",
        defaults: "1",
        params: &[
            b("mpp", "Mpp:", true, "Clear registration data, statistics and/or the selection of a sequence"),
            b("reg", "Reg:", true, "Clear registration data, statistics and/or the selection of a sequence"),
            b("sel", "Sel:", true, "Work on the selected frames only"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
            b("stat", "Stat:", true, "Clear registration data, statistics and/or the selection of a sequence"),
        ],
    },
    ParamTable {
        command: "seqcosme",
        defaults: "1 2",
        params: &[
            b("cfa", "Cfa:", false, "cosme on every selected image of a sequence (prefix cosme_)"),
            text("file", "File:", "2.lst", false, "File the command reads"),
            text("prefix", "Prefix:", "cosme_", false, "Prefix of the names of the frames the command writes"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "seqcosme_cfa",
        defaults: "1 2",
        params: &[
            b("cfa", "Cfa:", true, "cosme_cfa on every selected image of a sequence (prefix cosme_)"),
            text("file", "File:", "2.lst", false, "File the command reads"),
            text("prefix", "Prefix:", "cosme_", false, "Prefix of the names of the frames the command writes"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "seqcrop",
        defaults: "x 1 2 3 4",
        params: &[
            text("area", "Area:", "1,2,3,4", false, "Crop every selected image of a sequence (prefix cropped_)"),
            text("prefix", "Prefix:", "cropped_", false, "Prefix of the names of the frames the command writes"),
            text("seq", "Sequence:", "x", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "seqextract_green",
        defaults: "1",
        params: &[
            text("prefix", "Prefix:", "Green_", false, "Prefix of the names of the frames the command writes"),
            text("resample", "Resample:", "none", false, "Scale applied to the result"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
            b("upscale", "Upscale:", false, "Scale applied to the frame before the colour step"),
        ],
    },
    ParamTable {
        command: "seqextract_ha",
        defaults: "1",
        params: &[
            text("prefix", "Prefix:", "Ha_", false, "Prefix of the names of the frames the command writes"),
            text("resample", "Resample:", "none", false, "Scale applied to the result"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
            b("upscale", "Upscale:", false, "Scale applied to the frame before the colour step"),
        ],
    },
    ParamTable {
        command: "seqextract_haoiii",
        defaults: "1",
        params: &[
            text("prefix", "Prefix:", "", false, "Prefix of the names of the frames the command writes"),
            text("resample", "Resample:", "none", false, "Scale applied to the result"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
            b("upscale", "Upscale:", false, "Scale applied to the frame before the colour step"),
        ],
    },
    ParamTable {
        command: "seqfind_cosme",
        defaults: "1 2 3",
        params: &[
            b("cfa", "Cfa:", false, "find_cosme on every selected image of a sequence (prefix cc_)"),
            f("cold", "Cold:", 0.0, 1000.0, 2.0, 0.01, 3, "find_cosme on every selected image of a sequence (prefix cc_)"),
            f("hot", "Hot:", 0.0, 1000.0, 3.0, 0.01, 3, "find_cosme on every selected image of a sequence (prefix cc_)"),
            text("prefix", "Prefix:", "cc_", false, "Prefix of the names of the frames the command writes"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "seqfind_cosme_cfa",
        defaults: "1 2 3",
        params: &[
            b("cfa", "Cfa:", true, "find_cosme_cfa on every selected image of a sequence (prefix cc_)"),
            f("cold", "Cold:", 0.0, 1000.0, 2.0, 0.01, 3, "find_cosme_cfa on every selected image of a sequence (prefix cc_)"),
            f("hot", "Hot:", 0.0, 1000.0, 3.0, 0.01, 3, "find_cosme_cfa on every selected image of a sequence (prefix cc_)"),
            text("prefix", "Prefix:", "cc_", false, "Prefix of the names of the frames the command writes"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "seqfixbanding",
        defaults: "1 2 3",
        params: &[
            f("banding.amount", "Amount:", 0.0, 1000.0, 2.0, 0.01, 3, "fixbanding on every selected image of a sequence (prefix unband_)"),
            f("banding.sigma", "Sigma:", 0.0, 1000.0, 3.0, 0.01, 3, "fixbanding on every selected image of a sequence (prefix unband_)"),
            b("banding.vertical", "Vertical:", false, "fixbanding on every selected image of a sequence (prefix unband_)"),
            text("prefix", "Prefix:", "unband_", false, "Prefix of the names of the frames the command writes"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "seqght",
        defaults: "lights_ -D=1",
        params: &[
            f("inner.b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "ght on every selected image of a sequence (prefix stretch_)"),
            f("inner.bp", "BP:", 0.0, 1000.0, 0.0, 0.01, 3, "ght on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "inner.clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "ght on every selected image of a sequence (prefix stretch_)",
            },
            Param {
                key: "inner.colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "ght on every selected image of a sequence (prefix stretch_)",
            },
            f("inner.d", "D:", 0.0, 1000.0, 1.718281865119934, 0.01, 3, "ght on every selected image of a sequence (prefix stretch_)"),
            f("inner.hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "ght on every selected image of a sequence (prefix stretch_)"),
            f("inner.lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "ght on every selected image of a sequence (prefix stretch_)"),
            f("inner.sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "ght on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "PayneNormal" },
                tooltip: "ght on every selected image of a sequence (prefix stretch_)",
            },
            text("prefix", "Prefix:", "stretch_", false, "ght on every selected image of a sequence (prefix stretch_)"),
            text("seq", "Sequence:", "lights_", false, "ght on every selected image of a sequence (prefix stretch_)"),
        ],
    },
    ParamTable {
        command: "seqheader",
        defaults: "1 2",
        params: &[
            text("keys", "Keys:", "2", true, "FITS keywords the command reads or writes"),
            text("out", "Output:", "", false, "Name of the frame, of the sequence or of the file the command writes"),
            b("sel", "Sel:", false, "Work on the selected frames only"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "seqinvght",
        defaults: "lights_ -D=1",
        params: &[
            f("inner.b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "invght on every selected image of a sequence (prefix stretch_)"),
            f("inner.bp", "BP:", 0.0, 1000.0, 0.0, 0.01, 3, "invght on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "inner.clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "invght on every selected image of a sequence (prefix stretch_)",
            },
            Param {
                key: "inner.colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "invght on every selected image of a sequence (prefix stretch_)",
            },
            f("inner.d", "D:", 0.0, 1000.0, 1.718281865119934, 0.01, 3, "invght on every selected image of a sequence (prefix stretch_)"),
            f("inner.hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "invght on every selected image of a sequence (prefix stretch_)"),
            f("inner.lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "invght on every selected image of a sequence (prefix stretch_)"),
            f("inner.sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "invght on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "PayneInverse" },
                tooltip: "invght on every selected image of a sequence (prefix stretch_)",
            },
            text("prefix", "Prefix:", "stretch_", false, "invght on every selected image of a sequence (prefix stretch_)"),
            text("seq", "Sequence:", "lights_", false, "invght on every selected image of a sequence (prefix stretch_)"),
        ],
    },
    ParamTable {
        command: "seqinvmodasinh",
        defaults: "lights_ -D=1",
        params: &[
            f("inner.b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "invmodasinh on every selected image of a sequence (prefix stretch_)"),
            f("inner.bp", "BP:", 0.0, 1000.0, 0.0, 0.01, 3, "invmodasinh on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "inner.clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "invmodasinh on every selected image of a sequence (prefix stretch_)",
            },
            Param {
                key: "inner.colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "invmodasinh on every selected image of a sequence (prefix stretch_)",
            },
            f(
                "inner.d",
                "D:",
                0.0,
                1000.0,
                1.718281865119934,
                0.01,
                3,
                "invmodasinh on every selected image of a sequence (prefix stretch_)",
            ),
            f("inner.hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "invmodasinh on every selected image of a sequence (prefix stretch_)"),
            f("inner.lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "invmodasinh on every selected image of a sequence (prefix stretch_)"),
            f("inner.sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "invmodasinh on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "InvAsinh" },
                tooltip: "invmodasinh on every selected image of a sequence (prefix stretch_)",
            },
            text("prefix", "Prefix:", "stretch_", false, "invmodasinh on every selected image of a sequence (prefix stretch_)"),
            text("seq", "Sequence:", "lights_", false, "invmodasinh on every selected image of a sequence (prefix stretch_)"),
        ],
    },
    ParamTable {
        command: "seqlinstretch",
        defaults: "lights_ -BP=0.1",
        params: &[
            f("inner.b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "linstretch on every selected image of a sequence (prefix stretch_)"),
            f(
                "inner.bp",
                "BP:",
                0.0,
                1.0,
                0.10000000149011612,
                0.01,
                3,
                "linstretch on every selected image of a sequence (prefix stretch_)",
            ),
            Param {
                key: "inner.channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "inner.clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "linstretch on every selected image of a sequence (prefix stretch_)",
            },
            Param {
                key: "inner.colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "linstretch on every selected image of a sequence (prefix stretch_)",
            },
            f("inner.d", "D:", 0.0, 1000.0, 0.0, 0.01, 3, "linstretch on every selected image of a sequence (prefix stretch_)"),
            f("inner.hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "linstretch on every selected image of a sequence (prefix stretch_)"),
            f("inner.lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "linstretch on every selected image of a sequence (prefix stretch_)"),
            f("inner.sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "linstretch on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "Linear" },
                tooltip: "linstretch on every selected image of a sequence (prefix stretch_)",
            },
            text("prefix", "Prefix:", "stretch_", false, "linstretch on every selected image of a sequence (prefix stretch_)"),
            text("seq", "Sequence:", "lights_", false, "linstretch on every selected image of a sequence (prefix stretch_)"),
        ],
    },
    ParamTable {
        command: "seqmerge_cfa",
        defaults: "lights_ lights_ lights_ lights_ RGGB",
        params: &[
            Param {
                key: "pattern",
                label: "Pattern:",
                kind: ParamKind::Choice {
                    options: &[("RGGB", "RGGB"), ("BGGR", "BGGR"), ("GBRG", "GBRG"), ("GRBG", "GRBG")],
                    default: "RGGB",
                },
                tooltip: "merge_cfa on the images of four sequences (prefix mCFA_)",
            },
            text("prefix", "Prefix:", "mCFA_", false, "merge_cfa on the images of four sequences (prefix mCFA_)"),
            text("seqs", "Sequences:", "lights_,lights_,lights_,lights_", true, "merge_cfa on the images of four sequences (prefix mCFA_)"),
        ],
    },
    ParamTable {
        command: "seqmodasinh",
        defaults: "lights_ -D=1",
        params: &[
            f("inner.b", "B:", 0.0, 1000.0, 0.0, 0.01, 3, "modasinh on every selected image of a sequence (prefix stretch_)"),
            f("inner.bp", "BP:", 0.0, 1000.0, 0.0, 0.01, 3, "modasinh on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            Param {
                key: "inner.clip",
                label: "Clip:",
                kind: ParamKind::Choice { options: CLIP_MODES, default: "RgbBlend" },
                tooltip: "modasinh on every selected image of a sequence (prefix stretch_)",
            },
            Param {
                key: "inner.colour",
                label: "Colour:",
                kind: ParamKind::Choice { options: GHS_COLOUR, default: "Independent" },
                tooltip: "modasinh on every selected image of a sequence (prefix stretch_)",
            },
            f("inner.d", "D:", 0.0, 1000.0, 1.718281865119934, 0.01, 3, "modasinh on every selected image of a sequence (prefix stretch_)"),
            f("inner.hp", "HP:", 0.0, 1000.0, 1.0, 0.01, 3, "modasinh on every selected image of a sequence (prefix stretch_)"),
            f("inner.lp", "LP:", 0.0, 1000.0, 0.0, 0.01, 3, "modasinh on every selected image of a sequence (prefix stretch_)"),
            f("inner.sp", "SP:", 0.0, 1000.0, 0.0, 0.01, 3, "modasinh on every selected image of a sequence (prefix stretch_)"),
            Param {
                key: "inner.stretch",
                label: "Stretch:",
                kind: ParamKind::Choice { options: GHS_MODE, default: "Asinh" },
                tooltip: "modasinh on every selected image of a sequence (prefix stretch_)",
            },
            text("prefix", "Prefix:", "stretch_", false, "modasinh on every selected image of a sequence (prefix stretch_)"),
            text("seq", "Sequence:", "lights_", false, "modasinh on every selected image of a sequence (prefix stretch_)"),
        ],
    },
    ParamTable {
        command: "seqmtf",
        defaults: "lights_ 0.1 0.5 0.9",
        params: &[
            Param {
                key: "inner.channels",
                label: "Channels:",
                kind: ParamKind::Choice { options: &[("r", "Red"), ("g", "Green"), ("b", "Blue"), ("rgb", "All three")], default: "rgb" },
                tooltip: "Channels the command works on",
            },
            f(
                "inner.highlights",
                "Highlights:",
                0.0,
                1.0,
                0.8999999761581421,
                0.01,
                3,
                "mtf on every selected image of a sequence (prefix mtf_)",
            ),
            f("inner.midtones", "Midtones:", 0.0, 1.0, 0.5, 0.01, 3, "mtf on every selected image of a sequence (prefix mtf_)"),
            f(
                "inner.shadows",
                "Shadows:",
                0.0,
                1.0,
                0.10000000149011612,
                0.01,
                3,
                "mtf on every selected image of a sequence (prefix mtf_)",
            ),
            text("prefix", "Prefix:", "mtf_", false, "mtf on every selected image of a sequence (prefix mtf_)"),
            text("seq", "Sequence:", "lights_", false, "mtf on every selected image of a sequence (prefix mtf_)"),
        ],
    },
    ParamTable {
        command: "seqplatesolve",
        defaults: "1",
        params: &[
            text("dec", "Dec:", "", false, "Declination, in degrees"),
            text("focal", "Focal:", "", false, "Focal length of the instrument, in millimetres"),
            b("force", "Force:", false, "solve every frame of a sequence again, also those that already have a solution"),
            text("limitmag", "Limit magnitude:", "", false, "Faintest magnitude the search keeps"),
            b("noreg", "No registration:", false, "Skip the registration of the frames"),
            text("pixelsize", "Pixelsize:", "", false, "Size of a pixel of the sensor, in micrometres"),
            text("ra", "Ra:", "", false, "Right ascension, in degrees"),
            f("radius", "Radius:", 0.0, 1000.0, 4.0, 0.01, 3, "solve every frame of a sequence with the ASTAP solver and write its WCS"),
            text("sequence", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "seqresample",
        defaults: "1",
        params: &[
            b("clamp", "Clamp:", false, "Resample every selected image of a sequence (prefix scaled_, area interpolation by default)"),
            Param {
                key: "interp",
                label: "Interp:",
                kind: ParamKind::Choice {
                    options: &[
                        ("nearest", "nearest"),
                        ("linear", "linear"),
                        ("cubic", "cubic"),
                        ("area", "area"),
                        ("lanczos4", "lanczos4"),
                        ("none", "none"),
                    ],
                    default: "nearest",
                },
                tooltip: "Resample every selected image of a sequence (prefix scaled_, area interpolation by default)",
            },
            text(
                "prefix",
                "Prefix:",
                "scaled_",
                false,
                "Resample every selected image of a sequence (prefix scaled_, area interpolation by default)",
            ),
            text(
                "seq",
                "Sequence:",
                "1",
                false,
                "Resample every selected image of a sequence (prefix scaled_, area interpolation by default)",
            ),
            f(
                "size.scale",
                "Scale:",
                0.0,
                1000.0,
                1.0,
                0.01,
                3,
                "Resample every selected image of a sequence (prefix scaled_, area interpolation by default)",
            ),
        ],
    },
    ParamTable {
        command: "seqsplit_cfa",
        defaults: "1",
        params: &[
            text("prefix", "Prefix:", "CFA", false, "Prefix of the names of the frames the command writes"),
            text("resample", "Resample:", "none", false, "Scale applied to the result"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
            b("upscale", "Upscale:", false, "Scale applied to the frame before the colour step"),
        ],
    },
    ParamTable {
        command: "seqstat",
        defaults: "1 2",
        params: &[
            b("cfa", "Cfa:", false, "Statistics of every selected frame of a sequence into a CSV file (basic, main or full)"),
            text("csv", "Csv:", "2", false, "Statistics of every selected frame of a sequence into a CSV file (basic, main or full)"),
            Param {
                key: "option",
                label: "Option:",
                kind: ParamKind::Choice { options: &[("main", "main"), ("all", "all")], default: "main" },
                tooltip: "Statistics of every selected frame of a sequence into a CSV file (basic, main or full)",
            },
            text("seq", "Sequence:", "1", false, "Statistics of every selected frame of a sequence into a CSV file (basic, main or full)"),
        ],
    },
    ParamTable {
        command: "sequpdate_key",
        defaults: "1 2 3",
        params: &[
            text("op.comment", "Comment:", "", false, "Set, delete, rename a FITS keyword (or add a comment) in every selected frame"),
            text("op.key", "Key:", "2", false, "Set, delete, rename a FITS keyword (or add a comment) in every selected frame"),
            Param {
                key: "op.op",
                label: "Op:",
                kind: ParamKind::Choice { options: KEY_OPS, default: "set" },
                tooltip: "Set, delete, rename a FITS keyword (or add a comment) in every selected frame",
            },
            text("op.value", "Value:", "3", false, "Set, delete, rename a FITS keyword (or add a comment) in every selected frame"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable {
        command: "set",
        defaults: "",
        params: &[text("words", "Words:", "", true, "Set a preference by its group.key=value name")],
    },
    ParamTable { command: "set16bits", defaults: "", params: &[] },
    ParamTable { command: "set32bits", defaults: "", params: &[] },
    ParamTable {
        command: "setcompress",
        defaults: "",
        params: &[text("words", "Words:", "", true, "FITS compression setting (compressed writing is not available)")],
    },
    ParamTable {
        command: "setcpu",
        defaults: "1",
        params: &[i("threads", "Threads:", 1, 256, 1, "Number of worker threads for parallel commands")],
    },
    ParamTable {
        command: "setext",
        defaults: "fit",
        params: &[Param {
            key: "ext",
            label: "Ext:",
            kind: ParamKind::Choice { options: &[("fit", "fit"), ("fits", "fits"), ("fts", "fts")], default: "fit" },
            tooltip: "Default FITS extension",
        }],
    },
    ParamTable {
        command: "setmaster",
        defaults: "dark image.fit",
        params: &[
            text("file", "File:", "image.fit", false, "File the command reads"),
            text("kind", "Kind:", "dark", false, "Set the master calibration frame the calibrations fall back on"),
        ],
    },
    ParamTable {
        command: "setmem",
        defaults: "",
        params: &[text("words", "Words:", "", true, "Ratio of the available memory used for stacking, in [0.05, 4]")],
    },
    ParamTable {
        command: "setref",
        defaults: "1 2",
        params: &[
            i("image", "Image:", 0, 255, 2, "Set the reference image of a sequence (1-based)"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
        ],
    },
    ParamTable { command: "show_mask", defaults: "", params: &[] },
    ParamTable { command: "split_cfa", defaults: "", params: &[] },
    ParamTable {
        command: "stack",
        defaults: "1",
        params: &[
            b("fastnorm", "Fastnorm:", false, "Stack a sequence with the algorithms of the engine"),
            i("feather", "Feather:", 0, 255, 0, "Stack a sequence with the algorithms of the engine"),
            b("filter_included", "Filter included:", false, "Stack a sequence with the algorithms of the engine"),
            text("filters", "Filters:", "", false, "Stack a sequence with the algorithms of the engine"),
            b("force32b", "Force32b:", false, "Stack a sequence with the algorithms of the engine"),
            b("maximize", "Maximize:", false, "Stack a sequence with the algorithms of the engine"),
            text("method", "Method:", "sum", false, "Stack a sequence with the algorithms of the engine"),
            b("no_norm", "No norm:", false, "Stack a sequence with the algorithms of the engine"),
            text("norm", "Norm:", "none", false, "Stack a sequence with the algorithms of the engine"),
            b("output_norm", "Output norm:", false, "Stack a sequence with the algorithms of the engine"),
            b("overlap_norm", "Overlap norm:", false, "Stack a sequence with the algorithms of the engine"),
            Param {
                key: "rejection",
                label: "Rejection:",
                kind: ParamKind::Choice {
                    options: &[
                        ("none", "None"),
                        ("percentile", "Percentile"),
                        ("sigma", "Sigma"),
                        ("mad", "MAD"),
                        ("median", "Sigma from median"),
                        ("winsorized", "Winsorized"),
                        ("linear", "Linear fit"),
                        ("generalized", "Generalized"),
                    ],
                    default: "none",
                },
                tooltip: "Stack a sequence with the algorithms of the engine",
            },
            text("rejmaps", "Rejmaps:", "none", false, "Stack a sequence with the algorithms of the engine"),
            b("rgb_equal", "Rgb equal:", false, "Stack a sequence with the algorithms of the engine"),
            text("seq", "Sequence:", "1", false, "Stack a sequence with the algorithms of the engine"),
            f("sig_high", "Sig high:", 0.0, 1000.0, 0.0, 0.01, 3, "Stack a sequence with the algorithms of the engine"),
            f("sig_low", "Sig low:", 0.0, 1000.0, 0.0, 0.01, 3, "Stack a sequence with the algorithms of the engine"),
            b("upscale", "Upscale:", false, "Stack a sequence with the algorithms of the engine"),
            text("weight", "Weight:", "none", false, "Stack a sequence with the algorithms of the engine"),
        ],
    },
    ParamTable {
        command: "stackall",
        defaults: "",
        params: &[
            b("fastnorm", "Fastnorm:", false, "Stack every sequence of the working directory"),
            i("feather", "Feather:", 0, 255, 0, "Stack every sequence of the working directory"),
            b("filter_included", "Filter included:", false, "Stack every sequence of the working directory"),
            text("filters", "Filters:", "", false, "Stack every sequence of the working directory"),
            b("force32b", "Force32b:", false, "Stack every sequence of the working directory"),
            b("maximize", "Maximize:", false, "Stack every sequence of the working directory"),
            text("method", "Method:", "sum", false, "Stack every sequence of the working directory"),
            b("no_norm", "No norm:", false, "Stack every sequence of the working directory"),
            text("norm", "Norm:", "none", false, "Stack every sequence of the working directory"),
            b("output_norm", "Output norm:", false, "Stack every sequence of the working directory"),
            b("overlap_norm", "Overlap norm:", false, "Stack every sequence of the working directory"),
            Param {
                key: "rejection",
                label: "Rejection:",
                kind: ParamKind::Choice {
                    options: &[
                        ("none", "None"),
                        ("percentile", "Percentile"),
                        ("sigma", "Sigma"),
                        ("mad", "MAD"),
                        ("median", "Sigma from median"),
                        ("winsorized", "Winsorized"),
                        ("linear", "Linear fit"),
                        ("generalized", "Generalized"),
                    ],
                    default: "none",
                },
                tooltip: "Stack every sequence of the working directory",
            },
            text("rejmaps", "Rejmaps:", "none", false, "Stack every sequence of the working directory"),
            b("rgb_equal", "Rgb equal:", false, "Stack every sequence of the working directory"),
            f("sig_high", "Sig high:", 0.0, 1000.0, 0.0, 0.01, 3, "Stack every sequence of the working directory"),
            f("sig_low", "Sig low:", 0.0, 1000.0, 0.0, 0.01, 3, "Stack every sequence of the working directory"),
            b("upscale", "Upscale:", false, "Stack every sequence of the working directory"),
            text("weight", "Weight:", "none", false, "Stack every sequence of the working directory"),
        ],
    },
    ParamTable {
        command: "stat",
        defaults: "",
        params: &[text("words", "Words:", "", true, "Per-channel statistics of the image or the selection (Engine statistics)")],
    },
    ParamTable { command: "synthstar", defaults: "", params: &[] },
    ParamTable {
        command: "thresh",
        defaults: "1 2",
        params: &[
            Param {
                key: "mode",
                label: "Mode",
                kind: ParamKind::Choice {
                    options: &[
                        ("Clamp", "Clamp to a range"),
                        ("ClipLow", "Clip the low side"),
                        ("ClipHigh", "Clip the high side"),
                        ("ZeroLow", "Zero below a level"),
                        ("Binary", "Binarise inside a range"),
                    ],
                    default: "Clamp",
                },
                tooltip: "Which side of the range the threshold touches",
            },
            i("hi", "High:", 0, 255, 2, "High level of the range"),
            i("lo", "Low:", 0, 255, 1, "Low level of the range"),
            b("tss", "AstroT levels", false, "Take the levels as image values instead of ADU"),
            text("values", "Values:", "", false, "Levels of the float dialect, comma separated"),
        ],
    },
    ParamTable { command: "unclipstars", defaults: "", params: &[] },
    ParamTable {
        command: "unpurple",
        defaults: "",
        params: &[
            f(
                "mod",
                "Mod:",
                0.0,
                1000.0,
                1.0,
                0.01,
                3,
                "pull the blue of purple pixels towards the green (above thresh or in a star mask)",
            ),
            b("starmask", "Starmask:", false, "pull the blue of purple pixels towards the green (above thresh or in a star mask)"),
            f(
                "thresh",
                "Thresh:",
                0.0,
                1000.0,
                0.0,
                0.01,
                3,
                "pull the blue of purple pixels towards the green (above thresh or in a star mask)",
            ),
        ],
    },
    ParamTable {
        command: "unselect",
        defaults: "1 2 3",
        params: &[
            i("from", "From:", 1, 100000, 2, "Position or keyword the command starts from"),
            text("seq", "Sequence:", "1", false, "Sequence the command works on"),
            i("to", "To:", 1, 100000, 3, "Position or keyword the command ends at"),
        ],
    },
    ParamTable {
        command: "update_key",
        defaults: "1 2",
        params: &[
            text(
                "comment",
                "Comment:",
                "",
                false,
                "Set, delete (-delete key), rename (-modify key newkey) a FITS keyword or add a comment (-comment text)",
            ),
            text(
                "key",
                "Key:",
                "1",
                false,
                "Set, delete (-delete key), rename (-modify key newkey) a FITS keyword or add a comment (-comment text)",
            ),
            Param {
                key: "op",
                label: "Op:",
                kind: ParamKind::Choice { options: KEY_OPS, default: "set" },
                tooltip: "Set, delete (-delete key), rename (-modify key newkey) a FITS keyword or add a comment (-comment text)",
            },
            text(
                "value",
                "Value:",
                "2",
                false,
                "Set, delete (-delete key), rename (-modify key newkey) a FITS keyword or add a comment (-comment text)",
            ),
        ],
    },
    ParamTable { command: "bg", defaults: "", params: &[] },
    ParamTable { command: "bgnoise", defaults: "", params: &[] },
    ParamTable { command: "capabilities", defaults: "", params: &[] },
    ParamTable { command: "cdg", defaults: "", params: &[] },
    ParamTable { command: "clear", defaults: "", params: &[] },
    ParamTable { command: "clear_mask", defaults: "", params: &[] },
    ParamTable { command: "download_astap", defaults: "", params: &[] },
    ParamTable { command: "burn_display", defaults: "", params: &[] },
    ParamTable { command: "download_rar", defaults: "", params: &[] },
    ParamTable { command: "models", defaults: "", params: &[] },
    ParamTable { command: "check_updates", defaults: "", params: &[] },
    ParamTable { command: "download_update", defaults: "-dest={dest} -{install}", params: &[] },
    ParamTable { command: "dumpheader", defaults: "", params: &[] },
    ParamTable { command: "entropy", defaults: "", params: &[] },
    ParamTable { command: "exit", defaults: "", params: &[] },
    ParamTable { command: "extract_green", defaults: "", params: &[] },
    ParamTable { command: "fix_xtrans", defaults: "", params: &[] },
    ParamTable { command: "mask_autostretch", defaults: "", params: &[] },
    ParamTable { command: "offline", defaults: "", params: &[] },
    ParamTable { command: "online", defaults: "", params: &[] },
    ParamTable { command: "pwd", defaults: "", params: &[] },
    ParamTable { command: "unsetmag", defaults: "", params: &[] },
    ParamTable { command: "sequnsetmag", defaults: "", params: &[] },
    ParamTable { command: "clearstar", defaults: "", params: &[] },
    ParamTable { command: "reloadscripts", defaults: "", params: &[] },
    // VeraLux Suite: Professional Porting
    ParamTable {
        command: "veralux_alchemy",
        defaults: "",
        params: &[
            Param {
                key: "sensor_profile",
                label: "Sensor Profile",
                kind: ParamKind::Choice { options: VERALUX_SENSORS, default: "Generic OSC" },
                tooltip: "Overlap coefficients of the sensor used by the Quantum Unmixing.",
            },
            b(
                "quantum_unmix",
                "Quantum Unmixing (Ha/OIII Crosstalk Model)",
                false,
                "Separates Ha and OIII with the overlap coefficients of the sensor (dual-band crosstalk compensation).",
            ),
            b("bg_align", "Background Neutralization", true, "Aligns the OIII background to the Ha background."),
            b("auto_fit", "Auto Signal Fit (MAD)", true, "Equalizes the signal of the weak OIII to the strong Ha."),
            Param {
                key: "boost",
                label: "Manual Boost %",
                kind: ParamKind::Int { min: 50, max: 500, default: 100 },
                tooltip: "Multiplier of the OIII amplitude (100 = 1.0x).",
            },
            Param {
                key: "mix_r",
                label: "Palette Mixer: Red (OIII %)",
                kind: ParamKind::Int { min: 0, max: 100, default: 0 },
                tooltip: "0 = pure Ha, 100 = pure OIII.",
            },
            Param {
                key: "mix_g",
                label: "Palette Mixer: Green (OIII %)",
                kind: ParamKind::Int { min: 0, max: 100, default: 100 },
                tooltip: "0 = pure Ha, 100 = pure OIII.",
            },
            Param {
                key: "mix_b",
                label: "Palette Mixer: Blue (OIII %)",
                kind: ParamKind::Int { min: 0, max: 100, default: 100 },
                tooltip: "0 = pure Ha, 100 = pure OIII.",
            },
        ],
    },
    ParamTable {
        command: "veralux_curves",
        defaults: "",
        params: &[
            text(
                "rgbk",
                "RGB/K Curve",
                "0:0;1:1",
                false,
                "Control points x:y;x:y of the RGB/K curve (Akima spline, a line for two points).",
            ),
            text(
                "range_rgbk",
                "RGB/K Luminance Range",
                "",
                false,
                "min,max,feather: confines the RGB/K curve to this luminance range (empty: the whole image).",
            ),
            text("r", "Red Curve", "0:0;1:1", false, "Control points x:y;x:y of the Red curve (Akima spline, a line for two points)."),
            text(
                "range_r",
                "Red Luminance Range",
                "",
                false,
                "min,max,feather: confines the Red curve to this luminance range (empty: the whole image).",
            ),
            text("g", "Green Curve", "0:0;1:1", false, "Control points x:y;x:y of the Green curve (Akima spline, a line for two points)."),
            text(
                "range_g",
                "Green Luminance Range",
                "",
                false,
                "min,max,feather: confines the Green curve to this luminance range (empty: the whole image).",
            ),
            text("b", "Blue Curve", "0:0;1:1", false, "Control points x:y;x:y of the Blue curve (Akima spline, a line for two points)."),
            text(
                "range_b",
                "Blue Luminance Range",
                "",
                false,
                "min,max,feather: confines the Blue curve to this luminance range (empty: the whole image).",
            ),
            text(
                "l",
                "Luminance (Lab L) Curve",
                "0:0;1:1",
                false,
                "Control points x:y;x:y of the Luminance (Lab L) curve (Akima spline, a line for two points).",
            ),
            text(
                "range_l",
                "Luminance (Lab L) Luminance Range",
                "",
                false,
                "min,max,feather: confines the Luminance (Lab L) curve to this luminance range (empty: the whole image).",
            ),
            text(
                "s",
                "Saturation (HSV) Curve",
                "0:0;1:1",
                false,
                "Control points x:y;x:y of the Saturation (HSV) curve (Akima spline, a line for two points).",
            ),
            text(
                "range_s",
                "Saturation (HSV) Luminance Range",
                "",
                false,
                "min,max,feather: confines the Saturation (HSV) curve to this luminance range (empty: the whole image).",
            ),
            text(
                "c",
                "Chroma (Lab) Curve",
                "0:0;1:1",
                false,
                "Control points x:y;x:y of the Chroma (Lab) curve (Akima spline, a line for two points).",
            ),
            text(
                "range_c",
                "Chroma (Lab) Luminance Range",
                "",
                false,
                "min,max,feather: confines the Chroma (Lab) curve to this luminance range (empty: the whole image).",
            ),
        ],
    },
    ParamTable {
        command: "veralux_hms",
        defaults: "",
        params: &[
            Param {
                key: "working_space",
                label: "Sensor Profile (Luminance Weights)",
                kind: ParamKind::Choice { options: VERALUX_HMS_SPACES, default: "Rec.709 (Recommended)" },
                tooltip: "Defines the Luminance coefficients (Weights) used for the stretch.",
            },
            Param {
                key: "mode",
                label: "Processing Mode",
                kind: ParamKind::Choice { options: VERALUX_HMS_MODES, default: "ready_to_use" },
                tooltip: "Ready-to-Use: aesthetic, export-ready result with adaptive scaling and soft clipping. Scientific: raw, 100% mathematically consistent output for further processing.",
            },
            f("target_bg", "Target Bg", 0.05, 0.50, 0.20, 0.01, 2, "The desired median value for the background sky."),
            b("auto_log_d", "Auto-calculate Log D", false, "Solve the Log D that brings the background to the target before stretching."),
            f("log_d", "Log D", 0.0, 7.0, 2.0, 0.1, 2, "Hyperbolic stretch intensity (logarithmic)."),
            f(
                "protect_b",
                "Protect b",
                0.1,
                15.0,
                6.0,
                0.1,
                2,
                "Highlight protection: higher values protect bright structures and star cores.",
            ),
            f(
                "convergence_power",
                "Star Core Recovery (White Point)",
                1.0,
                10.0,
                3.5,
                0.1,
                1,
                "How fast saturated colours converge to white in the star cores.",
            ),
            Param {
                key: "unified",
                label: "Unified Color Strategy",
                kind: ParamKind::Int { min: -100, max: 100, default: 0 },
                tooltip: "Ready-to-Use only. Left: noise cleaning (shadow convergence). Right: highlight softening (lower grip). Center: pure vector.",
            },
            f(
                "color_grip",
                "Color Grip",
                0.0,
                1.0,
                1.0,
                0.05,
                2,
                "Scientific only. 1.0 = pure vector (colour ratios), lower values blend the scalar stretch.",
            ),
            f(
                "shadow_convergence",
                "Shadow Convergence",
                0.0,
                3.0,
                0.0,
                0.1,
                2,
                "Scientific only. Damps the vector grip in the shadows to clean the noise.",
            ),
            f(
                "linear_expansion",
                "Linear Expansion",
                0.0,
                1.0,
                0.0,
                0.01,
                2,
                "Scientific only. Expands the stretched luminance to the full range.",
            ),
            b(
                "adaptive_anchor",
                "Adaptive Anchor",
                false,
                "Black point from the histogram shape (morphological) instead of the percentile.",
            ),
        ],
    },
    ParamTable {
        command: "veralux_nox",
        defaults: "",
        params: &[
            Param {
                key: "aggression",
                label: "Signal Rejection %",
                kind: ParamKind::Int { min: 0, max: 100, default: 50 },
                tooltip: "How hard the model rejects the signal above it (nebulae, galaxies).",
            },
            f(
                "stiffness",
                "Membrane Stiffness",
                1.0,
                4.0,
                2.0,
                0.1,
                1,
                "Smoothness of the gradient model: higher values give a flatter, stiffer membrane.",
            ),
            b("automask", "Auto Star Veto", true, "Keeps the stars findstar detects out of the gradient model."),
        ],
    },
    ParamTable {
        command: "veralux_revela",
        defaults: "",
        params: &[
            Param {
                key: "texture",
                label: "Texture (Fine Detail)",
                kind: ParamKind::Int { min: 0, max: 100, default: 0 },
                tooltip: "Micro-contrast of the two finest wavelet scales.",
            },
            Param {
                key: "structure",
                label: "Structure (Mid Scales)",
                kind: ParamKind::Int { min: 0, max: 100, default: 0 },
                tooltip: "Volumetric enhancement of the mid wavelet scales (3 to 5).",
            },
            Param {
                key: "shadow_auth",
                label: "Shadow Authority",
                kind: ParamKind::Int { min: 0, max: 100, default: 33 },
                tooltip: "Noise gate: how far above the background the enhancement starts.",
            },
            b("protect_stars", "Isolate Stars (Prevent Raccoon Eyes)", true, "Protects the star cores and halos from sharpening."),
            b("return_mask", "Show Mask", false, "Shows the structure protection mask instead of the result."),
        ],
    },
    ParamTable {
        command: "veralux_silentium",
        defaults: "",
        params: &[
            Param {
                key: "intensity",
                label: "Noise Intensity",
                kind: ParamKind::Int { min: 0, max: 100, default: 25 },
                tooltip: "Strength of the wavelet thresholding (the window shows it divided by 50, Log S).",
            },
            Param {
                key: "detail_guard",
                label: "Detail Guard %",
                kind: ParamKind::Int { min: 0, max: 100, default: 50 },
                tooltip: "Protects the edges and fine structures of the signal from the denoise.",
            },
            Param {
                key: "chroma_strength",
                label: "Chroma Strength %",
                kind: ParamKind::Int { min: 0, max: 100, default: 30 },
                tooltip: "Strength of the colour noise suppression in Lab.",
            },
            Param {
                key: "deep_smooth",
                label: "Shadow Smoothness %",
                kind: ParamKind::Int { min: 0, max: 100, default: 10 },
                tooltip: "Extra smoothing of the pure background, where there is no signal.",
            },
            b("adaptive_noise", "Adaptive Noise Map", true, "Estimates the noise locally, block by block."),
            b("enable_chroma", "Chroma Denoise (Lab)", true, "Denoises the colour channels in Lab too; off: the luminance only."),
            b(
                "use_stars",
                "Star Protection (findstar)",
                true,
                "Protects the stars findstar detects and adapts the threshold to the local seeing.",
            ),
            b("auto_starless", "Auto Starless Detection", true, "No star protection when the frame has almost no stars."),
        ],
    },
    ParamTable {
        command: "veralux_starcomposer",
        defaults: "",
        params: &[
            view("starless", "Starless Base", true, "The starless image the stars are composed over (empty: the stars alone)."),
            Param {
                key: "sensor_profile",
                label: "Sensor Profile",
                kind: ParamKind::Choice { options: VERALUX_SC_SPACES, default: "Rec.709 (Recommended)" },
                tooltip: "Luminance weights of the vector engine.",
            },
            f(
                "log_d",
                "Star Intensity (Log D)",
                1.0,
                21.0,
                1.0,
                0.02,
                2,
                "Controls the global brightness stretch. Increase this to bring out faint stars.",
            ),
            f(
                "b_hardness",
                "Profile Hardness (b)",
                1.0,
                100.0,
                50.0,
                0.1,
                1,
                "Toe shaping: above 50 tighter stars and darker wings, below 50 softer, wider stars.",
            ),
            Param {
                key: "color_grip",
                label: "Color Grip (Blend) %",
                kind: ParamKind::Int { min: 0, max: 100, default: 50 },
                tooltip: "Blend between the vector engine (colour ratios) and the scalar engine (per channel).",
            },
            f(
                "shadow_convergence",
                "Shadow Conv (Hide Artifacts)",
                0.0,
                3.0,
                0.0,
                0.01,
                2,
                "Increases the scalar engine in dark areas to hide the chromatic noise left by star removal.",
            ),
            Param {
                key: "lsr",
                label: "Core Rejection (LSR) %",
                kind: ParamKind::Int { min: 0, max: 100, default: 0 },
                tooltip: "Removes large non-stellar structures (like galaxy cores) from the starmask.",
            },
            Param {
                key: "reduction",
                label: "Reduction (Erosion) %",
                kind: ParamKind::Int { min: 0, max: 100, default: 0 },
                tooltip: "Morphological erosion that shrinks the star diameters. Use with caution.",
            },
            Param {
                key: "healing",
                label: "Optical Healing (Halos)",
                kind: ParamKind::Int { min: 0, max: 20, default: 0 },
                tooltip: "Repairs chromatic aberration by aligning the chrominance to the luminance, close to the star cores.",
            },
            b("adaptive_anchor", "Adaptive Anchor", true, "Black point of the star mask from its lit samples (5th percentile)."),
            b("screen", "Screen Blend (Soft)", true, "Screen composition over the starless base; off: linear add."),
        ],
    },
    ParamTable {
        command: "veralux_vectra",
        defaults: "",
        params: &[
            Param {
                key: "hue_red",
                label: "Red Vector (0°): Hue Shift",
                kind: ParamKind::Int { min: -60, max: 60, default: 0 },
                tooltip: "Shifts the tonal angle of this color vector (degrees).",
            },
            Param {
                key: "sat_red",
                label: "Red Vector (0°): Saturation",
                kind: ParamKind::Int { min: -100, max: 100, default: 0 },
                tooltip: "Amplifies or reduces the vividness of this color (percent).",
            },
            Param {
                key: "hue_green",
                label: "Green Vector (120°): Hue Shift",
                kind: ParamKind::Int { min: -60, max: 60, default: 0 },
                tooltip: "Shifts the tonal angle of this color vector (degrees).",
            },
            Param {
                key: "sat_green",
                label: "Green Vector (120°): Saturation",
                kind: ParamKind::Int { min: -100, max: 100, default: 0 },
                tooltip: "Amplifies or reduces the vividness of this color (percent).",
            },
            Param {
                key: "hue_blue",
                label: "Blue Vector (240°): Hue Shift",
                kind: ParamKind::Int { min: -60, max: 60, default: 0 },
                tooltip: "Shifts the tonal angle of this color vector (degrees).",
            },
            Param {
                key: "sat_blue",
                label: "Blue Vector (240°): Saturation",
                kind: ParamKind::Int { min: -100, max: 100, default: 0 },
                tooltip: "Amplifies or reduces the vividness of this color (percent).",
            },
            Param {
                key: "hue_yellow",
                label: "Yellow Vector (60°): Hue Shift",
                kind: ParamKind::Int { min: -60, max: 60, default: 0 },
                tooltip: "Shifts the tonal angle of this color vector (degrees).",
            },
            Param {
                key: "sat_yellow",
                label: "Yellow Vector (60°): Saturation",
                kind: ParamKind::Int { min: -100, max: 100, default: 0 },
                tooltip: "Amplifies or reduces the vividness of this color (percent).",
            },
            Param {
                key: "hue_cyan",
                label: "Cyan Vector (180°): Hue Shift",
                kind: ParamKind::Int { min: -60, max: 60, default: 0 },
                tooltip: "Shifts the tonal angle of this color vector (degrees).",
            },
            Param {
                key: "sat_cyan",
                label: "Cyan Vector (180°): Saturation",
                kind: ParamKind::Int { min: -100, max: 100, default: 0 },
                tooltip: "Amplifies or reduces the vividness of this color (percent).",
            },
            Param {
                key: "hue_magenta",
                label: "Magenta Vector (300°): Hue Shift",
                kind: ParamKind::Int { min: -60, max: 60, default: 0 },
                tooltip: "Shifts the tonal angle of this color vector (degrees).",
            },
            Param {
                key: "sat_magenta",
                label: "Magenta Vector (300°): Saturation",
                kind: ParamKind::Int { min: -100, max: 100, default: 0 },
                tooltip: "Amplifies or reduces the vividness of this color (percent).",
            },
            Param {
                key: "shadow_auth",
                label: "Shadow Authority",
                kind: ParamKind::Int { min: 0, max: 100, default: 0 },
                tooltip: "Noise gate: protects the neutral background from the grading.",
            },
            b(
                "protect_stars",
                "White Star Integrity (Energy Protection)",
                true,
                "Keeps the star cores white with an energy-based star mask.",
            ),
        ],
    },
];

/// The commands of the registry whose only parameter is the line itself (`args`): the rows of
/// their window are rendered back into that line, so a dialog widget reaches the command.
///
/// The template is a list of words; a `[...]` group is written only when every `{key}` inside it
/// has a value (a check box that is on, a text that is not empty), and `{key}` is replaced by the
/// value of the row. A group that is only `[{key}]` over a check box writes the flag itself.
/// Text parameters that stand for a list (the frames of a mosaic, the control points of a curve)
/// are edited as one text field; the command expects the list its canonical defaults describe,
/// so the text is split into it before the call. A text that does not parse as the template
/// leaves the value alone and the command reports it.
pub fn normalize_lists(params: &[Param], base: Option<&Value>, mut values: Value) -> Value {
    let Some(Value::Object(base_map)) = base else { return values };
    for p in params {
        // The channel letters of a combo box over the three flags of the command.
        if matches!(p.kind, ParamKind::Choice { .. })
            && let Some(Value::Array(items)) = base_map.get(p.key)
            && items.len() == 3
            && items.iter().all(Value::is_boolean)
            && let Some(letters) = values.get(p.key).and_then(Value::as_str).map(str::to_ascii_lowercase)
            && !letters.is_empty()
            && letters.chars().all(|c| matches!(c, 'r' | 'g' | 'b'))
        {
            let flags: Vec<Value> = ["r", "g", "b"].iter().map(|c| Value::Bool(letters.contains(c))).collect();
            if let Value::Object(map) = &mut values {
                map.insert(p.key.to_string(), Value::Array(flags));
            }
            continue;
        }
        if !matches!(p.kind, ParamKind::Text { .. }) {
            continue;
        }
        let Some(text) = values.get(p.key).and_then(Value::as_str).map(str::to_string) else { continue };
        // An empty field asks for the default of the command (an optional level, a list with
        // nothing in it): the canonical default is the value the command reads then.
        if text.trim().is_empty()
            && let Some(default) = base_map.get(p.key).filter(|d| !d.is_string())
        {
            if let Value::Object(map) = &mut values {
                map.insert(p.key.to_string(), default.clone());
            }
            continue;
        }
        let Some(Value::Array(items)) = base_map.get(p.key) else { continue };
        let numbers = !items.is_empty() && items.iter().all(Value::is_number);
        // The channel letters of a combo box over the three flags of the command (the
        // correction brush's RGB selection).
        let flags = !items.is_empty() && items.iter().all(Value::is_boolean);
        // A curve is a list of points: the canonical default says so, and the dialog writes the
        // same pairs in one text field (the raw editor's four curves).
        let pairs =
            !items.is_empty() && items.iter().all(|e| e.get("x").is_some_and(Value::is_number) && e.get("y").is_some_and(Value::is_number));
        let tokens: Vec<&str> = text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty()).collect();
        let list: Vec<Value> = if flags {
            let letters = text.to_ascii_lowercase();
            if !letters.chars().all(|c| matches!(c, 'r' | 'g' | 'b')) {
                continue;
            }
            ["r", "g", "b"].iter().map(|c| serde_json::json!(letters.contains(c))).collect()
        } else if numbers {
            let parsed: Option<Vec<f64>> = tokens.iter().map(|t| t.parse::<f64>().ok()).collect();
            let Some(parsed) = parsed else { continue };
            // Whole numbers stay whole when the default list is (the corners of a crop).
            let whole = items.iter().all(|v| v.is_i64() || v.is_u64());
            parsed.into_iter().map(|v| if whole && v.fract() == 0.0 { serde_json::json!(v as i64) } else { serde_json::json!(v) }).collect()
        } else if pairs {
            let parsed: Option<Vec<f64>> = tokens.iter().map(|t| t.parse::<f64>().ok()).collect();
            let Some(parsed) = parsed else { continue };
            if parsed.len() % 2 != 0 {
                continue;
            }
            parsed.chunks_exact(2).map(|c| serde_json::json!({ "x": c[0], "y": c[1] })).collect()
        } else {
            tokens.into_iter().map(|t| serde_json::json!(t)).collect()
        };
        if let Value::Object(map) = &mut values {
            map.insert(p.key.to_string(), Value::Array(list));
        }
    }
    values
}

pub fn row_line(command: &str) -> Option<&'static str> {
    ROW_LINES.iter().find(|(name, _)| *name == command).map(|(_, line)| *line)
}

/// True for the rows a command gathers itself instead of reading them as parameters: the nine
/// coefficients of a 3x3 matrix (`m00` to `m22`), which `matrix_rows` turns into the matrix the
/// colour conversion reads.
#[cfg(test)]
fn gathered_row(key: &str) -> bool {
    let b = key.as_bytes();
    b.len() == 3 && b[0] == b'm' && b[1].is_ascii_digit() && b[2].is_ascii_digit() && b[1] < b'3' && b[2] < b'3'
}

/// The value of a row of a window: a key with a dot addresses a field of a nested object
/// (`inner.d` is `{"inner": {"d": ...}}`), so a dialog can show the rows of a sub-structure.
pub fn value_at<'a>(values: &'a Value, key: &str) -> Option<&'a Value> {
    let mut cur = values;
    for part in key.split('.') {
        cur = cur.get(part)?;
    }
    Some(cur)
}

/// The values of a window with the dotted rows written into the nested objects the command
/// reads: `{"inner.d": 1}` becomes `{"inner": {"d": 1}}`, and the other fields of the object keep
/// the values the canonical defaults give them.
pub fn expand_dotted(values: &Value) -> Value {
    let Some(map) = values.as_object() else { return values.clone() };
    let mut out = values.clone();
    for (key, value) in map {
        let parts: Vec<&str> = key.split('.').collect();
        if parts.len() < 2 || parts.iter().any(|p| p.is_empty()) {
            continue;
        }
        set_path(&mut out, &parts, value.clone());
    }
    out
}

fn set_path(target: &mut Value, parts: &[&str], value: Value) {
    if !target.is_object() {
        *target = Value::Object(serde_json::Map::new());
    }
    let Value::Object(o) = target else { return };
    let Some((first, rest)) = parts.split_first() else { return };
    if rest.is_empty() {
        o.insert((*first).to_string(), value);
        return;
    }
    let entry = o.entry((*first).to_string()).or_insert_with(|| Value::Object(serde_json::Map::new()));
    set_path(entry, rest, value);
}

/// True when the values of a call carry at least one row of the window of its command: a call
/// that only gives the line itself is left alone.
pub fn has_rows(command: &str, values: &Value) -> bool {
    table(command).is_some_and(|t| t.params.iter().any(|p| value_at(values, p.key).is_some()))
}

/// Render the template of [`row_line`] with the values of a window.
pub fn render_line(template: &str, values: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut group: Option<Vec<String>> = None;
    let mut group_open = true;
    for token in tokenize(template) {
        match token {
            Token::Open => {
                group = Some(Vec::new());
                group_open = true;
            }
            Token::Close => {
                if let Some(words) = group.take()
                    && group_open
                {
                    out.extend(words);
                }
            }
            Token::Word(text) => {
                let words = expand(&text, values);
                match (&mut group, words) {
                    (Some(words_group), Some(rendered)) => {
                        group_open = true;
                        words_group.extend(rendered);
                    }
                    (Some(_), None) => group_open = false,
                    (None, Some(rendered)) => out.extend(rendered),
                    (None, None) => {}
                }
            }
        }
    }
    out
}

enum Token {
    Open,
    Close,
    Word(String),
}

fn tokenize(template: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in template.chars() {
        match c {
            '[' => {
                if !cur.is_empty() {
                    out.push(Token::Word(std::mem::take(&mut cur)));
                }
                out.push(Token::Open);
            }
            ']' => {
                if !cur.is_empty() {
                    out.push(Token::Word(std::mem::take(&mut cur)));
                }
                out.push(Token::Close);
            }
            ' ' => {
                if !cur.is_empty() {
                    out.push(Token::Word(std::mem::take(&mut cur)));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(Token::Word(cur));
    }
    out
}

/// One word of the template with its placeholders filled; `None` when a placeholder has no value
/// to write (a check box that is off, an empty text, a number that was never set).
fn expand(text: &str, values: &Value) -> Option<Vec<String>> {
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '{' {
            word.push(c);
            continue;
        }
        let mut key = String::new();
        for c in chars.by_ref() {
            if c == '}' {
                break;
            }
            key.push(c);
        }
        match values.get(&key)? {
            // `[{flag}]` is the flag itself: the dash of `-{flag}` and the name replace it.
            Value::Bool(true) => {
                if word == "-" {
                    word.clear();
                    word.push('-');
                    word.push_str(&key);
                }
            }
            Value::Bool(false) | Value::Null | Value::Object(_) => return None,
            Value::Number(n) => word.push_str(&word_number(n)),
            Value::String(s) => {
                if s.is_empty() {
                    return None;
                }
                word.push_str(s);
            }
            Value::Array(a) => {
                let joined: Vec<String> = a.iter().map(crate::commands::value_word).collect();
                if joined.is_empty() {
                    return None;
                }
                word.push_str(&joined.join(","));
            }
        }
    }
    if word.is_empty() { None } else { Some(vec![word]) }
}

/// A number as the line of a command writes it: integers without a fraction, reals with the
/// shortest text that reads back to the same value.
fn word_number(n: &serde_json::Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    match n.as_f64() {
        Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
        Some(f) => format!("{f}"),
        None => n.to_string(),
    }
}

/// The templates that render the rows of a window back into the line of the command, for the
/// commands whose only parameter is that line (see [`row_line`]).
const ROW_LINES: &[(&str, &str)] = &[
    ("abs", ""),
    ("autocontrast", ""),
    ("autolevels", "-pct={pct}"),
    ("autowb", ""),
    ("avgproj", ""),
    ("background", "-method={method} -radius={radius}"),
    ("bgequalize", "-radius={radius}"),
    ("bitand", "-threshold={threshold}"),
    ("bitnot", "-threshold={threshold}"),
    ("bitor", "-threshold={threshold}"),
    ("blend", "-mode={mode} -opacity={opacity} -low={low} -high={high} -feather={feather} -channel={channel} -alpha={alpha}"),
    ("borderfill", "-width={width} -value={value}"),
    ("boxblur", "-radius={radius}"),
    ("bricon", "-brightness={brightness} -contrast={contrast}"),
    ("catsearch", "{name}"),
    ("ccmapply", "-m={m}"),
    ("chandiff", "-ch1={ch1} -ch2={ch2}"),
    ("channelsplit", "-prefix={prefix}"),
    ("chanratio", "-ch1={ch1} -ch2={ch2}"),
    ("chanstats", ""),
    ("checkerboard", "-size={size} -v0={v0} -v1={v1}"),
    ("clampimg", "-lo={lo} -hi={hi}"),
    ("clearroi", ""),
    ("clip", "-lo={lo} -hi={hi}"),
    ("closing", "-radius={radius}"),
    ("colorbalance", "-r={r} -g={g} -b={b}"),
    ("colortemp", "-temp={temp}"),
    ("compare", "{filename}"),
    ("complement", ""),
    ("conesearch", "-cat={cat} [{phot}] -obscode={obscode} -tag={tag} -log={log} -trix={trix} -out={out}"),
    ("contraststretch", ""),
    ("convolve", "-kernel={kernel} -size={size}"),
    ("correlation", "-ch1={ch1} -ch2={ch2}"),
    ("countabove", "-threshold={threshold}"),
    ("countrange", "-lo={lo} -hi={hi}"),
    ("createdark", ""),
    ("createflat", ""),
    ("cropregion", "-x={x} -y={y} -width={width} -height={height}"),
    ("darksub", "{filename}"),
    ("decontaminate", "-strength={strength}"),
    // The rows of the deconvolution window carry the settings of every kernel it selects and the
    // four rows of the parametric PSF, so the line keeps what the window shows.
    (
        "deconv",
        "-method={method} -psf_source={psf_source} -psf_radius={psf_radius} -psf_kurtosis={psf_kurtosis} -psf_aspect={psf_aspect} -psf_rotation={psf_rotation} -iters={iters} -sigma={sigma} -alpha={alpha} -reg={reg} -gdstep={gdstep} -sb_iters={sb_iters} -wiener_alpha={wiener_alpha} -vc_iters={vc_iters} -relax={relax} -ls_radial={ls_radial} -ls_angular={ls_angular} -ls_op={ls_op} [-{mul}]",
    ),
    ("deskew", "-angle={angle}"),
    ("detectcr", "-out={out} -sigma={sigma} -iters={iters}"),
    ("dilation", "-radius={radius} -iters={iters}"),
    ("dimensions", ""),
    ("emboss", "-angle={angle}"),
    ("erosion", "-radius={radius} -iters={iters}"),
    ("exp", ""),
    ("extractbackground", "-degree={degree}"),
    ("extractchannel", "-channel={channel}"),
    ("fillbg", "-radius={radius}"),
    ("fillconst", "-value={value}"),
    ("fillgradient", "-x0={x0} -y0={y0} -x1={x1} -y1={y1}"),
    ("findcompstars", "{star_name} -catalog={catalog} -dvmag={dvmag} -dbv={dbv} -emag={emag} -out={out}"),
    ("fixcr", "-radius={radius} -sigma={sigma}"),
    ("flatcorrect", "{filename}"),
    ("flatvignette", "-strength={strength}"),
    ("gammacorr", "-gamma={gamma}"),
    ("gradient", "-out={out} -degree={degree}"),
    ("grayscale", "-wr={wr} -wg={wg} -wb={wb}"),
    ("greyworld", ""),
    ("histeq", ""),
    ("histmatch", ""),
    ("histogram", "-out={out} -bins={bins}"),
    ("histspread", ""),
    ("hshift", "-shift={shift} -fill={fill}"),
    ("hstretch", "-midpoint={midpoint} -stretch={stretch}"),
    ("huerotate", "-degrees={degrees}"),
    ("imagearith", "{operand}"),
    ("imdiff", ""),
    ("imgstats", ""),
    ("infcount", ""),
    ("laplacian", ""),
    ("levels", "-black={black} -white={white} -gamma={gamma}"),
    ("livestack", "{filename}"),
    ("ln", ""),
    ("localcontrast", "-radius={radius} -strength={strength}"),
    ("logstretch", "-gamma={gamma}"),
    ("luminosity", "-amount={amount}"),
    ("maskblur", "-sigma={sigma}"),
    ("masksmooth", "-sigma={sigma}"),
    ("matchhist", "-ref={ref}"),
    ("maximum", "-radius={radius}"),
    ("maxproj", ""),
    ("mean", ""),
    ("medianfilter", "-radius={radius}"),
    ("medianval", ""),
    ("midtones", "-midpoint={midpoint}"),
    ("minimum", "-radius={radius}"),
    ("minproj", ""),
    ("monochrome", ""),
    ("morphogradient", "-radius={radius}"),
    ("nancount", ""),
    ("nchannels", ""),
    ("newproject", "-mode={mode} -width={width} -height={height} -channels={channels}"),
    ("noiseest", ""),
    ("normalize", "-method={method}"),
    ("offset_add", "-value={value}"),
    ("offsetsub", "{filename}"),
    ("opening", "-radius={radius}"),
    ("pad", "-left={left} -right={right} -top={top} -bottom={bottom} -fill={fill}"),
    ("pctstretch", "-lo={lo} -hi={hi}"),
    ("percentile", "-pct={pct}"),
    ("pixelget", "-x={x} -y={y} -channel={channel}"),
    ("pixelset", "-x={x} -y={y} -value={value} -channel={channel}"),
    ("pixval", "{x} {y}"),
    ("pm", "-expression={expression} -{rescale}"),
    ("power", "-exponent={exponent}"),
    ("powstretch", "-gamma={gamma}"),
    ("pseudocolor", "-scheme={scheme}"),
    ("radialgradient", "-cx={cx} -cy={cy} -v0={v0} -v1={v1}"),
    ("range", ""),
    ("rank", "-radius={radius} -rank={rank}"),
    ("reciprocal", ""),
    ("regionsum", "-x0={x0} -y0={y0} -x1={x1} -y1={y1}"),
    ("replace", "-old={old} -new={new} -tol={tol}"),
    ("replacenans", "-replacement={replacement}"),
    ("resizecanvas", "-width={width} -height={height} -anchor={anchor} -fill={fill}"),
    ("rldeconv", "-iters={iters} -sigma={sigma}"),
    ("satmask", "-out={out} -sigma={sigma}"),
    ("scircle", "-strength={strength}"),
    ("seqrl", "{sequencename} -loadpsf={loadpsf} -alpha={alpha} -iters={iters} -stop={stop} -gdstep={gdstep} [{tv}] [{fh}] [{mul}]"),
    ("seqsb", "{sequencename} -loadpsf={loadpsf} -alpha={alpha} -iters={iters}"),
    ("seqwiener", "{sequencename} -loadpsf={loadpsf} -alpha={alpha}"),
    ("setroi", "{x} {y} {w} {h}"),
    ("sigmaclip", "-sigma={sigma} -iters={iters}"),
    ("sobel", ""),
    ("sqrt", ""),
    ("square", ""),
    ("starlist", "-out={out} -threshold={threshold}"),
    ("starmask", "-sigma={sigma} -radius={radius}"),
    ("starnet", "-stride={stride} -upsample={upsample}"),
    ("start_ls", "-dark={dark} -flat={flat} [{rotate}] [{32bits}]"),
    ("stddev", ""),
    ("stop_ls", ""),
    ("stretchhistogram", "-out={out}"),
    ("sum", ""),
    ("swapchannels", "-ch1={ch1} -ch2={ch2}"),
    ("threshold", "-lo={lo} -hi={hi}"),
    ("trim", "-tol={tol}"),
    ("trixel", "[{p}]"),
    ("unique", "-tol={tol}"),
    ("vshift", "-shift={shift} -fill={fill}"),
    ("waveletdecomp", "-layers={layers}"),
    ("waveletdetail", "-layer={layer}"),
    ("wavelets", "-layers={layers} -strength={strength}"),
    ("wcs_grid", "-out={out} -step={step}"),
    ("wcsinfo", ""),
    ("zerocount", ""),
];

/// Dialog schema of a canonical command name.
pub fn table(command: &str) -> Option<&'static ParamTable> {
    TABLES.iter().find(|t| t.command == command)
}

#[cfg(test)]
mod palette_tests {
    use super::PALETTES;

    #[test]
    fn the_palette_picker_offers_every_palette_of_the_reference() {
        let names: Vec<&str> = PALETTES.iter().map(|(name, _)| *name).collect();
        for expected in ["SHO", "HOO", "HSO", "HOS", "OSS", "OHH", "OSH", "OHS", "HSS", "Foraxx", "Realistic1", "Realistic2"] {
            assert!(names.contains(&expected), "{expected} is missing from {names:?}");
        }
        assert_eq!(names.len(), 12);
    }
}

#[cfg(test)]
#[allow(clippy::print_stdout)] // the assertions read the fixtures field by field
mod tests {
    use super::{TABLES, render_line, row_line};
    use crate::Engine;
    use crate::ParamKind;
    use serde_json::Value;

    /// The value a tool window writes into the canonical parameters for one widget.
    fn widget_default(kind: ParamKind) -> Value {
        use serde_json::json;
        match kind {
            ParamKind::Float { default, .. } => json!(default),
            ParamKind::Int { default, .. } => json!(default),
            ParamKind::Bool { default } => json!(default),
            ParamKind::Choice { default, .. } => json!(default),
            ParamKind::IntChoice { default, .. } => json!(default),
            ParamKind::Text { default, .. } => json!(default),
            ParamKind::View { .. } => Value::Null,
            ParamKind::Path { .. } => json!(""),
            ParamKind::Info { .. } => Value::Null,
        }
    }

    /// Can `de` read a value of that widget into the key of the canonical dictionary? A widget
    /// whose type does not fit its key (a text field over a number, an integer over an option of
    /// a string) makes every apply of the dialog fail in serde, which is a silent dialog bug.
    fn fits(kind: ParamKind, v: &Value) -> bool {
        if v.is_null() {
            return true;
        }
        match kind {
            ParamKind::Float { .. } | ParamKind::Int { .. } | ParamKind::IntChoice { .. } => v.is_number(),
            ParamKind::Bool { .. } => v.is_boolean(),
            // A combo box of channel letters over the three flags of the command.
            ParamKind::Choice { .. } => v.is_string() || v.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(Value::is_boolean)),
            // A text field may stand for a list: the tool window splits it before the call, and
            // the canonical default says whether the list holds words, numbers or points. A
            // choice of channel letters may stand for the three flags of the command.
            ParamKind::Text { .. } => {
                v.is_string()
                    || v.as_array().is_some_and(|a| {
                        a.iter().all(|e| {
                            e.is_string()
                                || e.is_number()
                                || (e.get("x").is_some_and(Value::is_number) && e.get("y").is_some_and(Value::is_number))
                        })
                    })
            }
            ParamKind::Path { .. } => v.is_string(),
            ParamKind::View { .. } | ParamKind::Info { .. } => true,
        }
    }

    /// Every dialog key must exist in the canonical parameters of its command, so dialog values
    /// overlay real keys (a typo would be silently ignored by the command).
    /// Every dialog built on the line of its command fulfils that line: the rows rendered back
    /// with the values of the window parse again, and every value the window shows is in them.
    #[test]
    fn the_rows_of_a_dialog_render_the_line_of_its_command() {
        let e = Engine::new();
        let mut problems: Vec<String> = Vec::new();
        // The windows whose rows start empty and that need the user to fill them: what the window
        // shows is what the line gets, and the line the user completes parses.
        let filled: &[(&str, &str)] = &[
            ("catsearch", "M31"),
            ("compare", "image.fit"),
            ("darksub", "dark.fit"),
            ("findcompstars", "M31"),
            ("flatcorrect", "flat.fit"),
            ("imagearith", "image.fit add"),
            ("imdiff", "image.fit"),
            ("livestack", "image.fit"),
            ("matchhist", "-ref=image.fit"),
            ("offsetsub", "image.fit"),
            ("pixval", "1 2"),
            ("resizecanvas", "-width=100 -height=100"),
            ("seqrl", "lights_"),
            ("seqsb", "lights_"),
            ("seqwiener", "lights_"),
            ("setroi", "0 0 10 10"),
        ];
        for t in TABLES {
            let Some(template) = row_line(t.command) else { continue };
            let Some(spec) = e.find(t.command) else {
                problems.push(format!("{}: no such command", t.command));
                continue;
            };
            let Some(defaults) = e.dialog_defaults(t.command) else {
                problems.push(format!("{}: the defaults do not parse", t.command));
                continue;
            };
            // What the window shows: the canonical value of a row, or the default of its widget.
            let mut values = defaults.clone();
            for p in t.params {
                if super::value_at(&values, p.key).is_none()
                    && let Some(o) = values.as_object_mut()
                {
                    o.insert(p.key.to_string(), widget_default(p.kind));
                }
            }
            let line = render_line(template, &values);
            let is_empty = line.is_empty();
            if !is_empty && let Err(err) = (spec.parse)(&line) {
                problems.push(format!("{}: `{}` does not parse: {err}", t.command, line.join(" ")));
                continue;
            }
            for p in t.params {
                let Some(value) = values.get(p.key) else { continue };
                let empty = match value {
                    Value::Bool(b) => !*b,
                    Value::String(s) => s.is_empty(),
                    Value::Null => true,
                    _ => false,
                };
                let wrote = line.iter().any(|w| w.starts_with(&format!("-{}=", p.key)) || *w == format!("-{}", p.key));
                if empty == wrote {
                    problems.push(format!(
                        "{}: the row `{}` is {} in `{}`",
                        t.command,
                        p.key,
                        if empty { "empty but written" } else { "set but missing" },
                        line.join(" ")
                    ));
                }
            }
            // The line the user completes is the line the rows describe.
            if let Some((_, expected)) = filled.iter().find(|(name, _)| *name == t.command) {
                let words: Vec<String> = expected.split_whitespace().map(str::to_string).collect();
                if let Err(err) = (spec.parse)(&words) {
                    problems.push(format!("{}: the filled line `{expected}` does not parse: {err}", t.command));
                }
            }
        }
        assert!(problems.is_empty(), "{} dialog(s) do not render:\n{}", problems.len(), problems.join("\n"));
    }

    /// A dialog row reaches the command: the engine renders the rows of the window into the line
    /// the command reads, so a widget changes what the command does.
    #[test]
    fn a_dialog_row_reaches_the_command() {
        let mut e = Engine::new();
        let mut img = astrot_core::Image::filled(8, 4, 1, 0.5).expect("the image");
        img.set(0, 0, 0, 0.05);
        e.image = Some(img);
        // `clip -lo=0.2 -hi=0.8` on a frame of 0.5 and one sample of 0.05.
        e.exec_json("clip", &serde_json::json!({ "lo": 0.2, "hi": 0.8 })).expect("the rows of the window run clip");
        let img = e.image.as_ref().expect("the image");
        assert!((img.get(0, 0, 0).unwrap_or(0.0) - 0.2).abs() < 1e-6, "the low row did not reach the command");
        assert!((img.get(3, 3, 0).unwrap_or(0.0) - 0.5).abs() < 1e-6);
        // The radius of the blur is a row too.
        let mut img = astrot_core::Image::filled(9, 9, 1, 0.0).expect("the image");
        img.set(4, 4, 0, 1.0);
        e.image = Some(img);
        e.exec_json("boxblur", &serde_json::json!({ "radius": 2 })).expect("the rows of the window run boxblur");
        let img = e.image.as_ref().expect("the image");
        assert!(img.get(2, 4, 0).unwrap_or(0.0) > 0.0, "a radius of two reaches the samples around the centre");
    }

    /// Audit helper (run with `--nocapture`): for every command without a dialog, a line that
    /// parses and the canonical keys it produces, so the tables follow what the commands read.
    #[test]
    fn audit_command_param_keys() {
        let e = crate::Engine::new();
        let generic: &[&[&str]] = &[
            &[],
            &["1"],
            &["0"],
            &["1", "2"],
            &["image.fit"],
            &["image.fit", "1"],
            &["1", "image.fit"],
            &["image.fit", "image2.fit"],
            &["lights_"],
            &["lights_", "1"],
            &["x", "y"],
            &["1", "2", "3"],
            &["image.fit", "1", "2"],
            &["1", "1", "1", "1"],
            &["image.fit", "1", "2", "3"],
            &["x", "1", "2", "3", "4"],
            &["1", "2", "3", "4", "5"],
        ];
        // The commands whose line needs an argument the generic samples do not give.
        let special: &[(&str, &str)] = &[
            ("ccm", "1 0 0 0 1 0 0 0 1"),
            ("fmedian", "3 0.5"),
            ("ght", "-D=1"),
            ("invght", "-D=1"),
            ("modasinh", "-D=1"),
            ("invmodasinh", "-D=1"),
            ("invmtf", "0.1 0.5 0.9"),
            ("limit", "-clip"),
            ("linstretch", "-BP=0.1"),
            ("mask_bitpix", "16"),
            ("mask_blur", "-r=10"),
            ("mask_feather", "-dist=10"),
            ("mask_from_channel", "-channel=0"),
            ("mask_from_color", "-cr=0.5 -cg=0.5 -cb=0.5 -tol=0.1"),
            ("mask_from_stars", "0 -r=3"),
            ("matchhist", "-ref=image.fit"),
            ("merge_cfa", "image.fit image.fit image.fit image.fit RGGB"),
            ("resizecanvas", "-width=100 -height=100"),
            ("seqccm", "lights_ 1 0 0 0 1 0 0 0 1"),
            ("seqght", "lights_ -D=1"),
            ("seqinvght", "lights_ -D=1"),
            ("seqinvmodasinh", "lights_ -D=1"),
            ("seqmodasinh", "lights_ -D=1"),
            ("seqlinstretch", "lights_ -BP=0.1"),
            ("seqmerge_cfa", "lights_ lights_ lights_ lights_ RGGB"),
            ("seqmtf", "lights_ 0.1 0.5 0.9"),
            ("setext", "fit"),
            ("setmaster", "dark image.fit"),
        ];
        for c in e.commands() {
            if super::table(c.name).is_some() {
                continue;
            }
            let mut found = None;
            if let Some((_, line)) = special.iter().find(|(n, _)| *n == c.name) {
                let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
                if let Ok(v) = (c.parse)(&words) {
                    found = Some((words, v));
                }
            }
            for cand in generic {
                if found.is_some() {
                    break;
                }
                let words: Vec<String> = cand.iter().map(|w| (*w).to_string()).collect();
                if let Ok(v) = (c.parse)(&words) {
                    found = Some((words, v));
                }
            }
            match found {
                Some((words, v)) => {
                    println!("OK\t{}\t{}\t{}\t{}\t{}", c.name, words.join(" "), v, c.usage, c.summary);
                }
                None => println!("NONE\t{}\t{}\t{}", c.name, c.usage, c.summary),
            }
        }
    }

    /// Audit helper (run with `--nocapture`): the commands of the registry that still open no
    /// dialog, and the ones whose dialog has no row.
    #[test]
    fn audit_command_dialogs() {
        let e = crate::Engine::new();
        let mut missing = Vec::new();
        let mut empty = Vec::new();
        for c in e.commands() {
            match super::table(c.name) {
                None => missing.push(c.name),
                Some(t) if t.params.is_empty() => empty.push(c.name),
                Some(_) => {}
            }
        }
        println!("commands {} missing {} empty {}", e.commands().len(), missing.len(), empty.len());
        println!("MISSING: {}", missing.join(", "));
        println!("EMPTY: {}", empty.join(", "));
        assert!(missing.is_empty(), "{} command(s) open no dialog: {}", missing.len(), missing.join(", "));
    }

    #[test]
    fn table_keys_exist_in_canonical_defaults() {
        let e = Engine::new();
        let mut problems: Vec<String> = Vec::new();
        for t in TABLES {
            let v = e.dialog_defaults(t.command);
            assert!(v.is_some(), "{}: the defaults `{}` do not parse", t.command, t.defaults);
            let v = v.unwrap_or_default();
            for p in t.params {
                // Read-only labels (TStar's "Detected:" line) are not command parameters.
                if matches!(p.kind, ParamKind::Info { .. }) {
                    continue;
                }
                // The nine coefficients of a matrix are gathered from the rows of the window.
                if super::gathered_row(p.key) {
                    continue;
                }
                let Some(canonical) = super::value_at(&v, p.key) else {
                    // The rows of a command whose parameters are its line write nothing when they
                    // are empty: the key is absent from the line until the window fills it.
                    if row_line(t.command).is_some() {
                        continue;
                    }
                    problems.push(format!("{}: key `{}` missing from {v}", t.command, p.key));
                    continue;
                };
                if !fits(p.kind, canonical) {
                    problems.push(format!(
                        "{}: the widget of `{}` writes {:?} over the canonical {canonical}",
                        t.command,
                        p.key,
                        widget_default(p.kind)
                    ));
                    continue;
                }
                // The default the command reports must be one of the entries of the combo box,
                // otherwise the window shows an entry the command never gives back.
                if let (ParamKind::Choice { options, default }, Some(word)) = (p.kind, canonical.as_str())
                    && !word.is_empty()
                    && word != default
                    && !options.iter().any(|o| o.0.eq_ignore_ascii_case(word))
                {
                    problems.push(format!("{}: `{}` defaults to `{word}`, which is not one of {:?}", t.command, p.key, options));
                }
            }
        }
        assert!(problems.is_empty(), "{} dialog(s) do not fit their command:\n{}", problems.len(), problems.join("\n"));
    }

    /// One command line per fused tool, on the same synthetic frame: the single tool of every
    /// family must answer from the word list, not only from the rows of its window.
    #[test]
    fn the_fused_tools_run_from_a_command_line() {
        let dir = std::env::temp_dir().join(format!("astrot_fused_survey_{}", std::process::id()));
        let out_svg = dir.join("histogram.svg");
        let _ = std::fs::create_dir_all(&dir);
        let svg = out_svg.to_string_lossy().to_string();
        let lines = [
            "thresh -tss -lo=0.1 -hi=0.9".to_string(),
            "thresh -mode=binary -value=0.5".to_string(),
            "resizecanvas -width=80 -height=80 -anchor=center -fill=0".to_string(),
            "fmul -factor=1.2".to_string(),
            "fmul 1.2".to_string(),
            "scale_img 1.2".to_string(),
            "saturation -mode=pipeline -amount=1.2".to_string(),
            "saturation -mode=selective -huecenter=120 -strength=0.5".to_string(),
            "saturation -mode=chroma -curve=0:1,1:1.3".to_string(),
            "stat -full".to_string(),
            format!("histogram -bins=64 -out={svg}"),
            "histogram -channel=1 -dat".to_string(),
            "cosme -hot=0.9 -cold=0.05".to_string(),
            "wavelets -mode=layers -layers=3 -strength=1".to_string(),
            "wavelets -mode=atrous -layers=3 -type=1".to_string(),
            "wavelets -mode=decompose".to_string(),
            "wavelets -mode=detail".to_string(),
            "grayscale -wr=0.3 -wg=0.6 -wb=0.1".to_string(),
            "monochrome".to_string(),
            "background -method=poly -degree=1".to_string(),
            "deconv -method=rl -iters=2 -sigma=1".to_string(),
            "pm \"$T*0.5\"".to_string(),
            "pm \"$T*0.5\" -rescale".to_string(),
            "newproject -width=32 -height=32 -channels=3".to_string(),
            "resample 2".to_string(),
            "rescale 2".to_string(),
            "extractchannel -channel=1".to_string(),
            "spot_heal -x=10 -y=10 -radius=3".to_string(),
        ];
        let mut problems: Vec<String> = Vec::new();
        for line in lines {
            let mut e = Engine::new();
            e.cwd = dir.clone();
            let data: Vec<f32> = (0..64 * 64 * 3).map(|i| (i % 101) as f32 / 100.0).collect();
            e.image = Some(astrot_core::Image::from_planar(64, 64, 3, data).expect("a colour frame"));
            if let Err(err) = e.exec_line(&line) {
                problems.push(format!("`{line}`: {err}"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(problems.is_empty(), "{} line(s) of the fused tools do not run:\n{}", problems.len(), problems.join("\n"));
    }

    /// The widgets of the reference dialogs are there, with the defaults the reference shows.
    #[test]
    fn the_reference_dialogs_have_their_widgets() {
        let e = Engine::new();
        let keys = |command: &str| -> Vec<&'static str> {
            super::table(command).map(|t| t.params.iter().map(|p| p.key).collect()).expect(command)
        };
        assert_eq!(keys("curves"), ["points", "channels", "interp"]);
        assert_eq!(keys("align_channels"), ["ref", "sigma", "ttype"]);
        assert_eq!(keys("rgbcomp"), ["red", "green", "blue", "out"]);
        assert_eq!(keys("wcs_mosaic_builder"), ["files", "out"]);
        assert!(keys("deconv").contains(&"iters"));
        assert!(keys("spcc").contains(&"white_ref"));
        assert!(keys("show").contains(&"mode"));
        assert!(keys("convert").contains(&"debayer"));
        let curves = e.dialog_defaults("curves").expect("the curves defaults parse");
        assert_eq!(curves["channels"], "rgb");
        assert_eq!(curves["points"], serde_json::json!([0.0, 0.0, 0.25, 0.25, 0.75, 0.75, 1.0, 1.0]));
        // The deconvolution window keeps the RL settings of the reference as its own rows.
        let deconv = e.dialog_defaults("deconv").expect("the deconv defaults parse");
        assert_eq!(deconv["iters"], 10);
        assert_eq!(deconv["method"], "rl");
        assert_eq!(deconv["sigma"], 2.0);
        let show = e.dialog_defaults("show").expect("the show defaults parse");
        assert_eq!(show["mode"], "object");
        assert_eq!(show["name"], "M42");
    }
}
