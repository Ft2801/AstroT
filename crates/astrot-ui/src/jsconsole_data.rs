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

#[derive(Debug)]
pub struct Prop {
    pub name: &'static str,
    pub ty: &'static str,
    pub dflt: &'static str,
}
#[derive(Debug)]
pub struct ProcSpec {
    pub id: &'static str,
    pub cmd: &'static str,
    pub desc: &'static str,
    pub props: &'static [Prop],
    pub example: &'static str,
}
#[derive(Debug)]
pub struct ApiEntry {
    pub name: &'static str,
    pub desc: &'static str,
    pub ty: &'static str,
    pub props: &'static [(&'static str, &'static str)],
    pub methods: &'static [(&'static str, &'static str)],
    pub example: &'static str,
}

/// What a property of a process does beyond its value: the properties the reference carries without
/// reading them, and those that act only together with another one.
pub const PROPERTY_NOTES: &[(&str, &str)] = &[
    ("Saturation.protect", "Kept for compatibility with older scripts: the process does not read it."),
    ("GHS.inverse", "Kept for compatibility with older scripts: the process does not read it (use mode 1 for the inverse stretch)."),
    ("GHS.applyLog", "Kept for compatibility with older scripts: the process does not read it."),
    ("RAR.strength", "Kept for compatibility with older scripts: the process does not read it."),
    ("PCC.neutralizeBackground", "Kept for compatibility with older scripts: the background is always neutralised against its mean."),
    ("Binning.method", "Kept for compatibility with older scripts: binning always averages."),
    ("StarAnalysis.threshold", "Kept for compatibility with older scripts: the detection works on the luminance."),
    ("Stretch.hrSoftclipRolloff", "Kept for compatibility with older scripts: the high-range rescale does not read it."),
    ("Stretch.curvesBoost", "Used when applyCurves is true."),
    ("Stretch.hdrAmount", "Used when hdrCompress is true."),
    ("Stretch.hdrKnee", "Used when hdrCompress is true."),
    ("Stretch.lumaMode", "Used when lumaOnly is true: 0 Rec.709, 1 Rec.601, 2 Rec.2020."),
    ("Stretch.hrPedestal", "Used when highRange is true."),
    ("Stretch.hrSoftCeilPct", "Used when highRange is true."),
    ("Stretch.hrHardCeilPct", "Used when highRange is true."),
    ("Stretch.hrSoftclipThreshold", "Used when highRange is true."),
    ("SPCC.lpFilter2", "Kept for compatibility with older scripts: one light-pollution filter (lpFilter1) is applied."),
    ("SPCC.sepThreshold", "Kept for compatibility with older scripts: the stars come from the catalogue."),
    ("SPCC.maxStars", "Kept for compatibility with older scripts: the stars come from the catalogue."),
    ("SPCC.gaiaFallback", "Kept for compatibility with older scripts: the catalogue is chosen by the engine."),
    ("SPCC.linearMode", "Kept for compatibility with older scripts: the calibration is always linear."),
    ("SPCC.gradientMethod", "Used when runGradient is true: poly2 or poly3."),
    ("AlignChannels.method", "Kept for compatibility with older scripts: the channels are registered on stars."),
    ("AlignChannels.upscale", "Kept for compatibility with older scripts: the process does not read it."),
    ("ChannelCombination.lum", "A luminance file recombined in HSL at full blend after the composition."),
    ("CosmicClarity.scaleFactor", "Used in the super-resolution mode (mode 3)."),
];

pub const PROCESSES: &[ProcSpec] = &[
    ProcSpec {
        id: r"Curves",
        cmd: r"curves",
        desc: r"Non-linear tone-curve adjustment using splines.",
        props: &[
            Prop { name: r"points", ty: r"L", dflt: r"0,0,1,1" },
            Prop { name: r"red", ty: r"B", dflt: r"true" },
            Prop { name: r"green", ty: r"B", dflt: r"true" },
            Prop { name: r"blue", ty: r"B", dflt: r"true" },
        ],
        example: r"var c = new Curves();
c.points = [[0,0],[0.5,0.6],[1,1]];
c.executeOn(view.image);",
    },
    ProcSpec {
        id: r"Saturation",
        cmd: r"saturation",
        desc: r"Adjusts per-hue saturation using a curve.",
        props: &[
            Prop { name: r"amount", ty: r"D", dflt: r"1.0" },
            Prop { name: r"bgFactor", ty: r"D", dflt: r"1.0" },
            Prop { name: r"hueCenter", ty: r"D", dflt: r"0.0" },
            Prop { name: r"hueWidth", ty: r"D", dflt: r"360.0" },
            Prop { name: r"hueSmooth", ty: r"D", dflt: r"30.0" },
            Prop { name: r"protect", ty: r"B", dflt: r"false" },
        ],
        example: r"var s = new Saturation();
s.amount = 1.4; s.hueCenter = 200; s.hueWidth = 40;
s.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"SCNR",
        cmd: r"scnr",
        desc: r"Selective colour noise reduction - removes green noise contamination.",
        props: &[Prop { name: r"amount", ty: r"D", dflt: r"1.0" }, Prop { name: r"method", ty: r"I", dflt: r"0" }],
        example: r"var s = new SCNR();
s.amount = 0.8; s.method = 1;
s.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"GHS",
        cmd: r"ghs",
        desc: r"Generalised Hyperbolic Stretch - flexible non-linear histogram transform.",
        props: &[
            Prop { name: r"D", ty: r"D", dflt: r"0.0" },
            Prop { name: r"B", ty: r"D", dflt: r"0.0" },
            Prop { name: r"SP", ty: r"D", dflt: r"0.0" },
            Prop { name: r"LP", ty: r"D", dflt: r"0.0" },
            Prop { name: r"HP", ty: r"D", dflt: r"1.0" },
            Prop { name: r"BP", ty: r"D", dflt: r"0.0" },
            Prop { name: r"mode", ty: r"I", dflt: r"0" },
            Prop { name: r"colorMode", ty: r"I", dflt: r"0" },
            Prop { name: r"clipMode", ty: r"I", dflt: r"0" },
            Prop { name: r"inverse", ty: r"B", dflt: r"false" },
            Prop { name: r"applyLog", ty: r"B", dflt: r"false" },
            Prop { name: r"red", ty: r"B", dflt: r"true" },
            Prop { name: r"green", ty: r"B", dflt: r"true" },
            Prop { name: r"blue", ty: r"B", dflt: r"true" },
        ],
        example: r"var g = new GHS();
g.D = 5.0; g.B = 0.3; g.SP = 0.15;
g.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"Stretch",
        cmd: r"stat_stretch",
        desc: r"Statistical auto-stretch. Computes optimal midtone and black-point from image statistics.",
        props: &[
            Prop { name: r"targetMedian", ty: r"D", dflt: r"0.25" },
            Prop { name: r"linked", ty: r"B", dflt: r"true" },
            Prop { name: r"normalize", ty: r"B", dflt: r"false" },
            Prop { name: r"applyCurves", ty: r"B", dflt: r"false" },
            Prop { name: r"curvesBoost", ty: r"D", dflt: r"0.0" },
            Prop { name: r"blackpointSigma", ty: r"D", dflt: r"5.0" },
            Prop { name: r"noBlackClip", ty: r"B", dflt: r"false" },
            Prop { name: r"hdrCompress", ty: r"B", dflt: r"false" },
            Prop { name: r"hdrAmount", ty: r"D", dflt: r"0.0" },
            Prop { name: r"hdrKnee", ty: r"D", dflt: r"0.75" },
            Prop { name: r"lumaOnly", ty: r"B", dflt: r"false" },
            Prop { name: r"lumaMode", ty: r"I", dflt: r"0" },
            Prop { name: r"highRange", ty: r"B", dflt: r"false" },
            Prop { name: r"hrPedestal", ty: r"D", dflt: r"0.001" },
            Prop { name: r"hrSoftCeilPct", ty: r"D", dflt: r"99.0" },
            Prop { name: r"hrHardCeilPct", ty: r"D", dflt: r"99.99" },
            Prop { name: r"hrSoftclipThreshold", ty: r"D", dflt: r"0.98" },
            Prop { name: r"hrSoftclipRolloff", ty: r"D", dflt: r"2.0" },
        ],
        example: r"var s = new Stretch();
s.targetMedian = 0.25; s.highRange = true;
s.executeOn(view.image);",
    },
    ProcSpec {
        id: r"PixelMath",
        cmd: r"pixel_math",
        desc: r"Evaluates mathematical expressions on image pixels.",
        props: &[Prop { name: r"expression", ty: r"S", dflt: "\"\"" }, Prop { name: r"rescale", ty: r"B", dflt: r"false" }],
        example: "var pm = new PixelMath();
pm.expression = \"(r + g + b) / 3\";
pm.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"ArcsinhStretch",
        cmd: r"asinh",
        desc: r"Color-preserving non-linear stretch based on the inverse hyperbolic sine.",
        props: &[
            Prop { name: r"stretchFactor", ty: r"D", dflt: r"1.0" },
            Prop { name: r"blackPoint", ty: r"D", dflt: r"0.0" },
            Prop { name: r"humanLuminance", ty: r"B", dflt: r"false" },
        ],
        example: r"var a = new ArcsinhStretch();
a.stretchFactor = 100; a.blackPoint = 0.01;
a.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"HistogramStretch",
        cmd: r"mtf",
        desc: r"Traditional MTF histogram transform.",
        props: &[
            Prop { name: r"shadows", ty: r"D", dflt: r"0.0" },
            Prop { name: r"midtones", ty: r"D", dflt: r"0.5" },
            Prop { name: r"highlights", ty: r"D", dflt: r"1.0" },
            Prop { name: r"red", ty: r"B", dflt: r"true" },
            Prop { name: r"green", ty: r"B", dflt: r"true" },
            Prop { name: r"blue", ty: r"B", dflt: r"true" },
        ],
        example: r"var h = new HistogramStretch();
h.midtones = 0.05;
h.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"StarStretch",
        cmd: r"star_stretch",
        desc: r"Specialized non-linear growth pipeline for star images.",
        props: &[
            Prop { name: r"stretchAmount", ty: r"D", dflt: r"5.0" },
            Prop { name: r"colorBoost", ty: r"D", dflt: r"1.0" },
            Prop { name: r"scnr", ty: r"B", dflt: r"false" },
        ],
        example: r"var s = new StarStretch();
s.stretchAmount = 5.0;
s.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"MagentaCorrection",
        cmd: r"magenta_correction",
        desc: r"Removes magenta halos from stars.",
        props: &[
            Prop { name: r"amount", ty: r"D", dflt: r"0.5" },
            Prop { name: r"threshold", ty: r"D", dflt: r"0.1" },
            Prop { name: r"withStarMask", ty: r"B", dflt: r"false" },
        ],
        example: r"var m = new MagentaCorrection();
m.amount = 0.8; m.withStarMask = true;
m.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"TemperatureTint",
        cmd: r"temperature_tint",
        desc: r"White balance adjustment via color temperature and tint.",
        props: &[Prop { name: r"temperature", ty: r"D", dflt: r"0.0" }, Prop { name: r"tint", ty: r"D", dflt: r"0.0" }],
        example: r"var t = new TemperatureTint();
t.temperature = 10;
t.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"GraXpert",
        cmd: r"graxpert",
        desc: r"AI-powered background extraction and advanced noise reduction.",
        props: &[
            Prop { name: r"isDenoise", ty: r"B", dflt: r"false" },
            Prop { name: r"strength", ty: r"D", dflt: r"0.1" },
            Prop { name: r"smoothing", ty: r"D", dflt: r"0.1" },
            Prop { name: r"aiVersion", ty: r"S", dflt: "\"Latest (auto)\"" },
            Prop { name: r"useGpu", ty: r"B", dflt: r"true" },
        ],
        example: r"var gx = new GraXpert();
gx.isDenoise = true; gx.strength = 0.7;
gx.executeOn(view.image);",
    },
    ProcSpec {
        id: r"StarNet",
        cmd: r"starnet",
        desc: r"AI-powered star removal network separating stars from the background.",
        props: &[
            Prop { name: r"stride", ty: r"I", dflt: r"256" },
            Prop { name: r"isLinear", ty: r"B", dflt: r"true" },
            Prop { name: r"generateMask", ty: r"B", dflt: r"false" },
            Prop { name: r"upsample", ty: r"D", dflt: r"1.0" },
        ],
        example: r"var sn = new StarNet();
sn.stride = 256; sn.generateMask = true;
sn.executeOn(view.image);",
    },
    ProcSpec {
        id: r"CosmicClarity",
        cmd: r"cosmic_clarity",
        desc: r"Cosmic Clarity: sharpening, denoising, super-resolution, satellite and star removal, aberration correction.",
        props: &[
            Prop { name: r"mode", ty: r"I", dflt: r"0" },
            Prop { name: r"sharpenMode", ty: r"I", dflt: r"0" },
            Prop { name: r"stellarAmount", ty: r"D", dflt: r"0.5" },
            Prop { name: r"nonStellarAmount", ty: r"D", dflt: r"0.5" },
            Prop { name: r"nonStellarPSF", ty: r"D", dflt: r"3" },
            Prop { name: r"separateChannelsSharpen", ty: r"B", dflt: r"false" },
            Prop { name: r"autoPSF", ty: r"B", dflt: r"true" },
            Prop { name: r"denoiseLum", ty: r"D", dflt: r"0.5" },
            Prop { name: r"denoiseColor", ty: r"D", dflt: r"0.5" },
            Prop { name: r"denoiseMode", ty: r"I", dflt: r"0" },
            Prop { name: r"separateChannelsDenoise", ty: r"B", dflt: r"false" },
            Prop { name: r"scaleFactor", ty: r"I", dflt: r"1" },
            Prop { name: r"useGpu", ty: r"B", dflt: r"true" },
        ],
        example: r"var cc = new CosmicClarity();
cc.mode = 0; cc.stellarAmount = 0.5;
cc.executeOn(view.image);",
    },
    ProcSpec {
        id: r"RAR",
        cmd: r"rar",
        desc: r"AI-powered Aberration Remover.",
        props: &[
            Prop { name: r"strength", ty: r"D", dflt: r"1.0" },
            Prop { name: r"modelPath", ty: r"S", dflt: "\"\"" },
            Prop { name: r"patchSize", ty: r"I", dflt: r"512" },
            Prop { name: r"overlap", ty: r"I", dflt: r"64" },
            Prop { name: r"provider", ty: r"I", dflt: r"3" },
        ],
        example: r"var rar = new RAR();
rar.overlap = 32;
rar.executeOn(view.image);",
    },
    ProcSpec {
        id: r"ChannelCombination",
        cmd: r"rgbcomp",
        desc: r"Combine multiple grayscale images into a single RGB image.",
        props: &[
            Prop { name: r"red", ty: r"S", dflt: "\"\"" },
            Prop { name: r"green", ty: r"S", dflt: "\"\"" },
            Prop { name: r"blue", ty: r"S", dflt: "\"\"" },
            Prop { name: r"lum", ty: r"S", dflt: "\"\"" },
        ],
        example: r"var cc = new ChannelCombination();
cc.red = 'Image01';
cc.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"PerfectPalette",
        cmd: r"nb_normalization",
        desc: r"Automatically combine narrowband channels into standard palettes.",
        props: &[Prop { name: r"palette", ty: r"I", dflt: r"0" }],
        example: r"var pp = new PerfectPalette();
pp.palette = 0;
pp.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"ABE",
        cmd: r"abe",
        desc: r"Automatic Background Extraction - removes gradients from the image.",
        props: &[
            Prop { name: r"degree", ty: r"I", dflt: r"2" },
            Prop { name: r"samples", ty: r"I", dflt: r"100" },
            Prop { name: r"down", ty: r"I", dflt: r"4" },
            Prop { name: r"patch", ty: r"I", dflt: r"15" },
            Prop { name: r"rbf", ty: r"B", dflt: r"true" },
            Prop { name: r"smooth", ty: r"D", dflt: r"1.0" },
            Prop { name: r"normalize", ty: r"B", dflt: r"true" },
        ],
        example: r"var p = new ABE();
p.degree = 2;
p.samples = 100;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"CBE",
        cmd: r"cbe",
        desc: r"Catalog Background Extraction.",
        props: &[
            Prop { name: r"survey", ty: r"S", dflt: "\"CDS/P/DSS2/red\"" },
            Prop { name: r"scale", ty: r"I", dflt: r"256" },
            Prop { name: r"protectStars", ty: r"B", dflt: r"true" },
            Prop { name: r"gradientMap", ty: r"B", dflt: r"false" },
        ],
        example: r"var p = new CBE();
p.survey = 'CDS/P/DSS2/color';
p.scale = 256;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"PCC",
        cmd: r"pcc",
        desc: r"Photometric Color Calibration using plate-solved star data.",
        props: &[Prop { name: r"neutralizeBackground", ty: r"B", dflt: r"true" }],
        example: r"var p = new PCC();
p.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"SPCC",
        cmd: r"spcc",
        desc: r"Spectrophotometric Color Calibration.",
        props: &[
            Prop { name: r"whiteRef", ty: r"S", dflt: "\"G2V\"" },
            Prop { name: r"sensor", ty: r"S", dflt: "\"(None)\"" },
            Prop { name: r"filter", ty: r"S", dflt: "\"(None)\"" },
            Prop { name: r"lpFilter", ty: r"S", dflt: "\"(None)\"" },
            Prop { name: r"rFilter", ty: r"S", dflt: "\"(None)\"" },
            Prop { name: r"gFilter", ty: r"S", dflt: "\"(None)\"" },
            Prop { name: r"bFilter", ty: r"S", dflt: "\"(None)\"" },
            Prop { name: r"lpFilter1", ty: r"S", dflt: "\"(None)\"" },
            Prop { name: r"lpFilter2", ty: r"S", dflt: "\"(None)\"" },
            Prop { name: r"bgMethod", ty: r"S", dflt: "\"None\"" },
            Prop { name: r"sepThreshold", ty: r"D", dflt: r"5" },
            Prop { name: r"maxStars", ty: r"I", dflt: r"300" },
            Prop { name: r"gaiaFallback", ty: r"B", dflt: r"true" },
            Prop { name: r"useFullMatrix", ty: r"B", dflt: r"false" },
            Prop { name: r"linearMode", ty: r"B", dflt: r"true" },
            Prop { name: r"runGradient", ty: r"B", dflt: r"false" },
            Prop { name: r"gradientMethod", ty: r"S", dflt: "\"poly3\"" },
        ],
        example: r"var p = new SPCC();
p.whiteRef = 'G2V';
p.rFilter = 'Antlia Red';
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"BackgroundNeutralization",
        cmd: r"background_neutralization",
        desc: r"Neutralize the background to a flat neutral grey.",
        props: &[
            Prop { name: r"left", ty: r"I", dflt: r"0" },
            Prop { name: r"top", ty: r"I", dflt: r"0" },
            Prop { name: r"width", ty: r"I", dflt: r"100" },
            Prop { name: r"height", ty: r"I", dflt: r"100" },
        ],
        example: r"var p = new BackgroundNeutralization();
p.left = 0; p.top = 0;
p.width = 100; p.height = 100;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"SelectiveColor",
        cmd: r"selective_color",
        desc: r"Hue-targeted colour adjustment.",
        props: &[
            Prop { name: r"hueStart", ty: r"D", dflt: r"340" },
            Prop { name: r"hueEnd", ty: r"D", dflt: r"20" },
            Prop { name: r"smoothness", ty: r"D", dflt: r"10" },
            Prop { name: r"minChroma", ty: r"D", dflt: r"0.05" },
            Prop { name: r"intensity", ty: r"D", dflt: r"1" },
            Prop { name: r"invert", ty: r"B", dflt: r"false" },
            Prop { name: r"cyan", ty: r"I", dflt: r"0" },
            Prop { name: r"magenta", ty: r"I", dflt: r"0" },
            Prop { name: r"yellow", ty: r"I", dflt: r"0" },
            Prop { name: r"red", ty: r"I", dflt: r"0" },
            Prop { name: r"green", ty: r"I", dflt: r"0" },
            Prop { name: r"blue", ty: r"I", dflt: r"0" },
            Prop { name: r"luminance", ty: r"I", dflt: r"0" },
            Prop { name: r"saturation", ty: r"I", dflt: r"0" },
            Prop { name: r"contrast", ty: r"I", dflt: r"0" },
        ],
        example: r"var p = new SelectiveColor();
p.hueStart = 0; p.hueEnd = 30;
p.red = 10; p.saturation = 20;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"AlignChannels",
        cmd: r"align_channels",
        desc: r"Align R/G/B channels to correct chromatic shift.",
        props: &[
            Prop { name: r"referenceChannel", ty: r"I", dflt: r"1" },
            Prop { name: r"method", ty: r"I", dflt: r"0" },
            Prop { name: r"upscale", ty: r"B", dflt: r"false" },
        ],
        example: r"var p = new AlignChannels();
p.method = 0; p.referenceChannel = 1;
p.executeOn(view.image);
view.refresh();",
    },
    ProcSpec {
        id: r"Debayer",
        cmd: r"debayer",
        desc: r"Debayer (demosaic) a raw Bayer-pattern image to RGB.",
        props: &[Prop { name: r"pattern", ty: r"S", dflt: "\"AUTO\"" }, Prop { name: r"method", ty: r"I", dflt: r"4" }],
        example: r"var p = new Debayer();
p.pattern = 'RGGB'; p.method = 1;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"Morphology",
        cmd: r"morphology",
        desc: r"Morphological operations: erosion, dilation, opening, closing, gradients, top-hats.",
        props: &[
            Prop { name: r"operation", ty: r"I", dflt: r"0" },
            Prop { name: r"kernelSize", ty: r"I", dflt: r"3" },
            Prop { name: r"iterations", ty: r"I", dflt: r"1" },
        ],
        example: r"var p = new Morphology();
p.operation = 1; p.kernelSize = 3;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"Clahe",
        cmd: r"clahe",
        desc: r"Contrast-Limited Adaptive Histogram Equalisation.",
        props: &[
            Prop { name: r"clipLimit", ty: r"D", dflt: r"2.0" },
            Prop { name: r"gridSize", ty: r"I", dflt: r"8" },
            Prop { name: r"opacity", ty: r"D", dflt: r"1.0" },
        ],
        example: r"var p = new Clahe();
p.clipLimit = 2.0; p.gridSize = 16;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"ExtractLuminance",
        cmd: r"extract_luminance",
        desc: r"Extract the luminance channel from an RGB image.",
        props: &[
            Prop { name: r"method", ty: r"I", dflt: r"0" },
            Prop { name: r"weightR", ty: r"D", dflt: r"0.2126" },
            Prop { name: r"weightG", ty: r"D", dflt: r"0.7152" },
            Prop { name: r"weightB", ty: r"D", dflt: r"0.0722" },
        ],
        example: r"var p = new ExtractLuminance();
p.method = 0;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"RecombineLuminance",
        cmd: r"recombine_luminance",
        desc: r"Recombine a luminance image with an RGB image.",
        props: &[
            Prop { name: r"luminanceSource", ty: r"q", dflt: r"0" },
            Prop { name: r"colorSpace", ty: r"I", dflt: r"0" },
            Prop { name: r"blend", ty: r"D", dflt: r"1.0" },
        ],
        example: r"var p = new RecombineLuminance();
p.luminanceSource = 'Lum';
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"NBtoRGBStars",
        cmd: r"nb_rgb_stars",
        desc: r"Map narrowband data into RGB star colours.",
        props: &[
            Prop { name: r"haPath", ty: r"S", dflt: "\"\"" },
            Prop { name: r"oiiiPath", ty: r"S", dflt: "\"\"" },
            Prop { name: r"siiPath", ty: r"S", dflt: "\"\"" },
            Prop { name: r"ratio", ty: r"D", dflt: r"0.3" },
            Prop { name: r"stretch", ty: r"D", dflt: r"5" },
            Prop { name: r"saturation", ty: r"D", dflt: r"1" },
        ],
        example: r"var p = new NBtoRGBStars();
p.ratio = 0.5;
p.saturation = 1.2;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"Binning",
        cmd: r"binning",
        desc: r"Bin pixels to reduce resolution and increase SNR.",
        props: &[Prop { name: r"factor", ty: r"I", dflt: r"2" }, Prop { name: r"method", ty: r"I", dflt: r"0" }],
        example: r"var p = new Binning();
p.factor = 2;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"PlateSolving",
        cmd: r"platesolve",
        desc: r"Astrometric plate-solving to embed WCS coordinates.",
        props: &[
            Prop { name: r"raHint", ty: r"D", dflt: r"0" },
            Prop { name: r"decHint", ty: r"D", dflt: r"0" },
            Prop { name: r"radius", ty: r"D", dflt: r"4" },
            Prop { name: r"pixelScale", ty: r"D", dflt: r"0" },
        ],
        example: r"var p = new PlateSolving();
p.raHint = 280.0; p.decHint = 40.0;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"Upscale",
        cmd: r"resample",
        desc: r"Resample the image: nearest, bilinear, bicubic or Lanczos4.",
        props: &[Prop { name: r"factor", ty: r"D", dflt: r"2.0" }, Prop { name: r"method", ty: r"I", dflt: r"3" }],
        example: r"var p = new Upscale();
p.factor = 2;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"CropRotate",
        cmd: r"crop_rotate",
        desc: r"Crop and rotate the image.",
        props: &[
            Prop { name: r"left", ty: r"I", dflt: r"0" },
            Prop { name: r"top", ty: r"I", dflt: r"0" },
            Prop { name: r"width", ty: r"I", dflt: r"0" },
            Prop { name: r"height", ty: r"I", dflt: r"0" },
            Prop { name: r"angle", ty: r"D", dflt: r"0.0" },
        ],
        example: r"var p = new CropRotate();
p.angle = 90.0;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"StarAnalysis",
        cmd: r"star_analysis",
        desc: r"Detect and measure stars: FWHM, eccentricity, flux.",
        props: &[Prop { name: r"threshold", ty: r"D", dflt: r"3.0" }],
        example: r"var p = new StarAnalysis();
p.threshold = 0.05;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"WavescaleHDR",
        cmd: r"wavescale_hdr",
        desc: r"Wavelet-based HDR compression for nebula detail.",
        props: &[Prop { name: r"layers", ty: r"I", dflt: r"5" }, Prop { name: r"amount", ty: r"D", dflt: r"0.5" }],
        example: r"var p = new WavescaleHDR();
p.layers = 5; p.amount = 0.5;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"StarHaloRemoval",
        cmd: r"star_halo_removal",
        desc: r"Reduce halos around bright stars.",
        props: &[
            Prop { name: r"radius", ty: r"D", dflt: r"50" },
            Prop { name: r"strength", ty: r"D", dflt: r"1" },
            Prop { name: r"threshold", ty: r"D", dflt: r"3" },
        ],
        example: r"var p = new StarHaloRemoval();
p.radius = 50;
p.strength = 1.0;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"AstroSpike",
        cmd: r"astrospike",
        desc: r"Add synthetic diffraction spikes to bright stars.",
        props: &[
            Prop { name: r"quantity", ty: r"I", dflt: r"4" },
            Prop { name: r"angle", ty: r"D", dflt: r"45" },
            Prop { name: r"length", ty: r"D", dflt: r"300" },
            Prop { name: r"spikeWidth", ty: r"D", dflt: r"1" },
            Prop { name: r"globalScale", ty: r"D", dflt: r"1" },
            Prop { name: r"intensity", ty: r"D", dflt: r"1" },
            Prop { name: r"colorSaturation", ty: r"D", dflt: r"1" },
            Prop { name: r"hueShift", ty: r"D", dflt: r"0" },
            Prop { name: r"secondaryIntensity", ty: r"D", dflt: r"0.3" },
            Prop { name: r"secondaryLength", ty: r"D", dflt: r"120" },
            Prop { name: r"secondaryOffset", ty: r"D", dflt: r"45" },
            Prop { name: r"enableHalo", ty: r"B", dflt: r"false" },
            Prop { name: r"haloIntensity", ty: r"D", dflt: r"0.5" },
            Prop { name: r"haloScale", ty: r"D", dflt: r"5" },
        ],
        example: r"var p = new AstroSpike();
p.quantity = 4; p.length = 100;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"StarRecomposition",
        cmd: r"star_recomposition",
        desc: r"Recompose separated stars back into the image.",
        props: &[Prop { name: r"starLayer", ty: r"q", dflt: r"0" }, Prop { name: r"stretch", ty: r"D", dflt: r"1.0" }],
        example: r"var p = new StarRecomposition();
p.starLayer = 'Stars';
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"NarrowbandNormalization",
        cmd: r"nb_normalization",
        desc: r"Normalize narrowband channel intensities.",
        props: &[
            Prop { name: r"scenario", ty: r"I", dflt: r"0" },
            Prop { name: r"mode", ty: r"I", dflt: r"1" },
            Prop { name: r"shadowBoost", ty: r"D", dflt: r"0.25" },
            Prop { name: r"highlights", ty: r"D", dflt: r"1.0" },
        ],
        example: r"var p = new NarrowbandNormalization();
p.scenario = 0;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"ContinuumSubtraction",
        cmd: r"continuum_subtract",
        desc: r"Subtract broadband continuum from a narrowband image.",
        props: &[
            Prop { name: r"continuumSource", ty: r"q", dflt: r"0" },
            Prop { name: r"redFactor", ty: r"D", dflt: r"1" },
            Prop { name: r"greenFactor", ty: r"D", dflt: r"1" },
            Prop { name: r"blueFactor", ty: r"D", dflt: r"1" },
        ],
        example: r"var p = new ContinuumSubtraction();
p.continuumSource = 'Stars';
p.redFactor = 0.8;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"MultiscaleDecomp",
        cmd: r"multiscale_decomp",
        desc: r"Multi-scale wavelet decomposition and reconstruction.",
        props: &[Prop { name: r"layers", ty: r"I", dflt: r"4" }, Prop { name: r"detailAmount", ty: r"D", dflt: r"1.0" }],
        example: r"var p = new MultiscaleDecomp();
p.layers = 5;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"ImageBlending",
        cmd: r"image_blend",
        desc: r"Blend two images together with a configurable mode.",
        props: &[
            Prop { name: r"topImage", ty: r"q", dflt: r"0" },
            Prop { name: r"mode", ty: r"I", dflt: r"0" },
            Prop { name: r"opacity", ty: r"D", dflt: r"1.0" },
            Prop { name: r"lowRange", ty: r"D", dflt: r"0.0" },
            Prop { name: r"highRange", ty: r"D", dflt: r"1.0" },
            Prop { name: r"feather", ty: r"D", dflt: r"0.0" },
            Prop { name: r"targetChannel", ty: r"I", dflt: r"3" },
        ],
        example: r"var p = new ImageBlending();
p.mode = 4; p.opacity = 50;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"AberrationInspector",
        cmd: r"aberration_inspector",
        desc: r"Analyse star shapes across the field for optical aberrations.",
        props: &[Prop { name: r"gridSize", ty: r"I", dflt: r"3" }, Prop { name: r"cropSize", ty: r"I", dflt: r"256" }],
        example: r"var p = new AberrationInspector();
p.gridSize = 3; p.cropSize = 256;
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"BlinkComparator",
        cmd: r"blink_comparator",
        desc: r"Visual blink comparison between two images.",
        props: &[
            Prop { name: r"secondImage", ty: r"q", dflt: r"0" },
            Prop { name: r"mode", ty: r"I", dflt: r"0" },
            Prop { name: r"gain", ty: r"D", dflt: r"1.0" },
        ],
        example: r"var p = new BlinkComparator();
p.secondImage = 'Reference';
p.executeOn(view.image);",
    },
    ProcSpec {
        id: r"WCSMosaic",
        cmd: r"@ui:WCSMosaic",
        desc: r"WCS-aligned mosaic assembly from multiple frames.",
        props: &[Prop { name: r"secondImage", ty: r"q", dflt: r"0" }, Prop { name: r"featherRadius", ty: r"I", dflt: r"100" }],
        example: r"var p = new WCSMosaic();
p.mode = 0;
p.executeOn(view.image);",
    },
];

/// API reference catalog, in the exact order the C++ widget lists it
/// (globals first, then the process classes).
pub const API_ENTRIES: &[ApiEntry] = &[
    ApiEntry {
        name: r"Console",
        desc: r"Logging facility. Output appears in the Script Console.",
        ty: r"global",
        props: &[],
        methods: &[
            (r"log(msg)", r"Print an informational message."),
            (r"warn(msg)", r"Print a warning message (yellow)."),
            (r"error(msg)", r"Print an error message (red)."),
            (r"info(msg)", r"Print an info message with [INFO] prefix."),
        ],
        example: r"Console.log('Hello, AstroT!');
Console.warn('Low memory');
Console.error('File not found');",
    },
    ApiEntry {
        name: r"App",
        desc: r"Application context. Access open image windows, open files, and control the app.",
        ty: r"global",
        props: &[],
        methods: &[
            (r"activeWindow()", r"Returns JSView for the focused image window, or null."),
            (r"windows()", r"Returns array of JSView for all open image windows."),
            (r"open(filePath)", r"Open an image file and return its JSView."),
            (r"sleep(ms)", r"Pause execution for the given number of milliseconds."),
            (r"log(message, type)", r"Log to the app console. type: 0=Info, 1=Success, 2=Warning, 3=Error."),
            (r"undo()", r"Undo the last step of the active image; returns its label."),
            (r"redo()", r"Redo the step undone last on the active image; returns its label."),
            (
                r"run(commandLine, [view])",
                r"Run any command of the engine as typed in the console (every tool, script command and sequence command), on the view or the active one. Returns the text of the command, throws its error.",
            ),
            (r"commands()", r"Array of the names of every command run() accepts."),
            (r"version()", r"The version of the application, as text."),
            (r"appName()", r"The name of the application."),
            (
                r"menu(path)",
                r"Invoke one entry of the menus as a click does ('Process/Stretch Tools/Curves Transformation', or its label alone): a tool window opens, a command runs on the active image. Returns the full path.",
            ),
            (r"menus()", r"Array of the full paths of every menu entry menu() accepts."),
        ],
        example: r"var view = App.activeWindow();
if (view) {
  Console.log('Active: ' + view.title);
  // Any tool of the engine, with its options as in the console:
  Console.log(App.run('planet_wavelets -hf-size=8 -hf=20', view));
  Console.log(App.commands().length + ' commands available');
}",
    },
    ApiEntry {
        name: r"View",
        desc: r"An open image window, as returned by App.activeWindow(), App.windows() and App.open(). Every process, Tool and App.run accepts a view (or its image, or its id) as target.",
        ty: r"global",
        props: &[
            (r"id", r"Identifier of the window (read-only); App.run and Tool.executeOn accept it in place of the view."),
            (r"title", r"Title of the window (read-only)."),
            (r"width", r"Image width in pixels when the view was read (read-only)."),
            (r"height", r"Image height in pixels when the view was read (read-only)."),
            (r"filePath", r"Path of the file the image was opened from, empty for a new image (read-only)."),
            (r"image", r"The Image of the window: its pixels, statistics and histogram, always the current state."),
        ],
        methods: &[
            (r"refresh()", r"Repaint the window (processes refresh it on their own; needed after setPixel edits)."),
            (r"pushUndo(label)", r"Store the current pixels as one step of the history, named label, before direct pixel edits."),
            (
                r"setPreviewLUT(luts)",
                r"Preview a transfer curve without touching the data: luts is [lutR, lutG, lutB], each an array of values in [0..1] over the data levels (65536 entries for full precision). The display uses it in place of its stretch until clearPreviewLUT() or the end of the script.",
            ),
            (r"clearPreviewLUT()", r"Return the window to its normal display stretch."),
        ],
        example: r"var views = App.windows();
for (var i = 0; i < views.length; i++) {
  var v = views[i];
  Console.log(v.id + ': ' + v.title + ' ' + v.width + 'x' + v.height + ' ' + v.filePath);
}",
    },
    ApiEntry {
        name: r"Tool / Tools",
        desc: r"Every tool of AstroT with every parameter of its window, for complete custom workflows. The properties of a Tool are the rows of the window of the tool, with the same names, ranges and defaults; executeOn runs it the way the Apply button does (one step of the history). The Tools section of this reference lists them all.",
        ty: r"global",
        props: &[],
        methods: &[
            (r"new Tool(name)", r"A tool with the values its window opens on (see Tools.list for the names)."),
            (
                r"tool.executeOn([view])",
                r"Run the tool on the view (an App window, its image, or its id) or on the active one. Returns the log of the tool, throws its error.",
            ),
            (r"tool.parameters()", r"The current values as a plain object."),
            (r"tool.info()", r"Name, summary, command syntax, defaults and the description of every parameter."),
            (r"Tools.list()", r"Array of the names of every tool."),
            (r"Tools.params(name)", r"Array of the parameters of a tool: key, label, type, min, max, default, options, tooltip."),
            (r"Tools.defaults(name)", r"The values the window of the tool opens on."),
            (r"Tools.info(name)", r"The same description of a tool by its name, without creating it."),
            (r"Tools.create(name)", r"Same as new Tool(name)."),
            (r"Tools.run(name, values, [view])", r"Create the tool, set the given values and run it."),
        ],
        example: r"var view = App.activeWindow();
var w = new Tool('planet_wavelets');
w.hf_size = 8; w.hf = 20; w.noise = 3;
w.executeOn(view);
Tools.run('asinh', { beta: 30, clip_mode: 'Clip' }, view);",
    },
    ApiEntry {
        name: r"Dialog",
        desc: r"Creates a native AstroT tool dialog window. Supports layout-based UI with Labels, Buttons, Sliders, and more.",
        ty: r"ui",
        props: &[
            (r"windowTitle", "Title bar text. Default: \"Script Dialog\"."),
            (r"width", r"Initial dialog width in pixels. Default: 380."),
            (r"height", r"Initial dialog height in pixels. Default: 240."),
        ],
        methods: &[
            (r"setSizer(layout)", r"Set the root VerticalSizer or HorizontalSizer."),
            (r"execute()", r"Show the dialog and block the script until it is closed. Returns 1 (ok) or 0 (cancel)."),
            (r"ok()", r"Close the dialog with result 1 (from a button callback)."),
            (r"cancel()", r"Close the dialog with result 0 (from a button callback)."),
        ],
        example: r"var d = new Dialog();
d.windowTitle = 'My Tool';
var sizer = new VerticalSizer();
var lbl = new Label('Smoothing:');
sizer.add(lbl);
var sl = new Slider();
sl.min = 0; sl.max = 100;
sizer.add(sl);
var btnOk = new PushButton('Apply');
btnOk.onClick = function() { d.ok(); };
sizer.add(btnOk);
d.setSizer(sizer);
if (d.execute() === 1) {
  Console.log('Value: ' + sl.value);
}",
    },
    ApiEntry {
        name: r"VerticalSizer / HorizontalSizer",
        desc: r"Layout containers that stack controls vertically or horizontally. Nest them to build complex UIs.",
        ty: r"ui",
        props: &[(r"spacing", r"Pixels between items. Default: 6."), (r"margin", r"Content margin in pixels. Default: 0.")],
        methods: &[
            (r"add(control, stretch)", r"Add a control or nested sizer. Optional stretch factor (default 0)."),
            (r"addStretch(factor)", r"Insert a flexible spacer. Expands to fill available space."),
            (r"addSpacing(pixels)", r"Insert a fixed gap of the given pixel size."),
        ],
        example: r"var vs = new VerticalSizer();
var hs = new HorizontalSizer();
hs.add(new Label('Name:'));
hs.addStretch();
vs.add(hs);
vs.addSpacing(8);
d.setSizer(vs);",
    },
    ApiEntry {
        name: r"Label",
        desc: r"A static text label.",
        ty: r"ui",
        props: &[
            (r"text", r"The label text (supports HTML)."),
            (r"wordWrap", r"Enable word-wrapping. Default: false."),
            (r"alignment", r"Qt alignment flags as int. Default: Left+VCenter."),
        ],
        methods: &[],
        example: r"var lbl = new Label('<b>Smoothing Factor</b>');
lbl.wordWrap = true;",
    },
    ApiEntry {
        name: r"PushButton",
        desc: r"A clickable button. Assign a JS function to onClick.",
        ty: r"ui",
        props: &[
            (r"text", r"Button label."),
            (r"checkable", r"If true, the button acts as a toggle. Default: false."),
            (r"checked", r"Current toggle state."),
            (r"onClick", r"JS function called when clicked."),
        ],
        methods: &[],
        example: r"var btn = new PushButton('Apply');
btn.onClick = function() {
  Console.log('Clicked!');
  d.ok();
};",
    },
    ApiEntry {
        name: r"Slider",
        desc: r"A horizontal integer range slider.",
        ty: r"ui",
        props: &[
            (r"min", r"Minimum value. Default: 0."),
            (r"max", r"Maximum value. Default: 100."),
            (r"value", r"Current value."),
            (r"step", r"Single step increment. Default: 1."),
            (r"onValueChanged", r"JS function(newValue) called on every change."),
        ],
        methods: &[],
        example: r"var sl = new Slider();
sl.min = 0; sl.max = 200; sl.value = 50;
sl.onValueChanged = function(v) { Console.log(v); };",
    },
    ApiEntry {
        name: r"SpinBox",
        desc: r"A floating-point numeric input with up/down arrows.",
        ty: r"ui",
        props: &[
            (r"min", r"Minimum value. Default: 0.0."),
            (r"max", r"Maximum value. Default: 1.0."),
            (r"value", r"Current value."),
            (r"step", r"Increment per click. Default: 0.01."),
            (r"precision", r"Decimal places shown. Default: 2."),
            (r"suffix", "Unit suffix string (e.g. \" px\")."),
            (r"onValueChanged", r"JS function(newValue) called on change."),
        ],
        methods: &[],
        example: r"var sp = new SpinBox();
sp.min = 0.0; sp.max = 5.0; sp.step = 0.05;
sp.suffix = ' σ';",
    },
    ApiEntry {
        name: r"CheckBox",
        desc: r"A toggleable checkbox with a text label.",
        ty: r"ui",
        props: &[
            (r"text", r"Label text."),
            (r"checked", r"True when checked. Default: false."),
            (r"onToggled", r"JS function(checked) called on state change."),
        ],
        methods: &[],
        example: r"var cb = new CheckBox('Link channels');
cb.checked = true;
cb.onToggled = function(v) { Console.log('Linked: ' + v); };",
    },
    ApiEntry {
        name: r"ComboBox",
        desc: r"A drop-down selection list.",
        ty: r"ui",
        props: &[
            (r"selectedIndex", r"Currently selected item index. Default: 0."),
            (r"currentText", r"Text of the currently selected item (read-only)."),
            (r"items", r"Array of all item strings (read-only)."),
            (r"onIndexChanged", r"JS function(index) called when selection changes."),
        ],
        methods: &[(r"addItem(text)", r"Append an item to the list."), (r"clearItems()", r"Remove all items.")],
        example: r"var cb = new ComboBox();
cb.addItem('Linear');
cb.addItem('Logarithmic');
cb.selectedIndex = 0;
cb.onIndexChanged = function(i) { Console.log('Mode: ' + i); };",
    },
    ApiEntry {
        name: r"ScriptHistogram",
        desc: r"An embeddable histogram display widget. Shows per-channel histograms with optional ghost overlay, log scale, grid, and transform curve. Feed data from JSImage::computeHistogram().",
        ty: r"ui",
        props: &[
            (r"logScale", r"Use logarithmic Y axis. Default: false."),
            (r"showGrid", r"Draw grid lines. Default: true."),
            (r"showCurve", r"Draw transform curve overlay. Default: true."),
            (r"minHeight", r"Minimum height in pixels. Default: 120."),
        ],
        methods: &[
            (r"setData(data, channels)", r"Feed histogram bins from computeHistogram(). data is Array of Arrays."),
            (r"setGhostData(data, channels)", r"Feed a reference histogram shown as a faint overlay."),
            (r"setCurve(lut)", r"Set the transform curve overlay. lut is an Array of [0..1] floats."),
            (r"clear()", r"Remove all data and the curve overlay."),
        ],
        example: r"var hist = new ScriptHistogram();
hist.logScale = false;
hist.showGrid = true;
sizer.add(hist, 1); // stretch=1 so it expands
// Feed data:
var data = view.image.computeHistogram(256);
hist.setData(data, view.image.channels);",
    },
    ApiEntry {
        name: r"Widgets (common members)",
        desc: r"Every control and sizer of a Dialog has these properties too, and each property has a set method (label.setText('x'), slider.setOnValueChanged(f), dialog.setDialogWidth(400)). Changes made from a handler show at once in the open window.",
        ty: r"ui",
        props: &[
            (r"enabled", r"False greys the control out and ignores its input. Default: true."),
            (r"visible", r"False hides the control and frees its room. Default: true."),
            (r"toolTip", r"Text shown when the pointer rests on the control."),
            (r"minWidth / maxWidth", r"Width limits in pixels."),
            (r"minHeight / maxHeight", r"Height limits in pixels."),
        ],
        methods: &[(
            r"onSliderPressed / onSliderReleased",
            r"Slider only: functions called when the handle is grabbed and let go (for a preview on release).",
        )],
        example: r"var apply = new PushButton('Apply');
apply.enabled = false;
apply.toolTip = 'Pick a mode first';
combo.onIndexChanged = function(i) { apply.enabled = i > 0; };",
    },
    ApiEntry {
        name: r"Processes (common members)",
        desc: r"Every process object (new Curves(), new GHS(), ...) has these methods. The properties of each process are listed in its own entry with type and default.",
        ty: r"global",
        props: &[],
        methods: &[
            (
                r"executeOn(target)",
                r"Run the process on a view, its image, a standalone Image, or the active window when target is omitted. One step of the history; throws when it fails (no image, missing input image, model not installed).",
            ),
            (r"parameters()", r"The current property values as a plain object."),
            (r"name()", r"The class name of the process ('Curves', 'GHS', ...)."),
        ],
        example: r"var g = new GHS();
g.D = 3.0; g.SP = 0.1;
Console.log(JSON.stringify(g.parameters()));
try { g.executeOn(App.activeWindow()); } catch (e) { Console.error(e); }",
    },
    ApiEntry {
        name: r"Image",
        desc: r"The pixels of a window (view.image) or a standalone buffer (new Image()) loaded from disk, processed and saved without opening a window. Values are in [0..1], channels 0, 1, 2 are red, green and blue.",
        ty: r"data",
        props: &[
            (r"width", r"Image width in pixels (read-only)."),
            (r"height", r"Image height in pixels (read-only)."),
            (r"channels", r"Number of channels - 1 (mono) or 3 (RGB) (read-only)."),
            (r"isValid", r"True if the image contains data (read-only)."),
            (r"filePath", r"Path of the file the image was opened from, empty for a new image (read-only)."),
            (r"objectName", r"The name of the object in the header of the image, empty without one (read-only)."),
        ],
        methods: &[
            (r"load(filePath)", r"Load an image file, in any format the application opens."),
            (
                r"save(filePath, format, bits)",
                r"Save to disk, in the format of the extension of the file; bits: 0=8, 1=16, 2=32int, 3=32float.",
            ),
            (r"getPixel(x, y, ch)", r"Read a single pixel value [0..1]."),
            (r"setPixel(x, y, ch, v)", r"Write a single pixel value [0..1]."),
            (r"clone()", r"Return a deep copy of this image."),
            (r"medians()", r"Per-channel median values as array."),
            (r"getStatistics()", r"Object { min, max, mean, median }, each an array with one value per channel, in [0..1]."),
            (
                r"computeHistogram(bins)",
                r"Per-channel histogram as nested array: one array of bins counts per channel (bins defaults to 256).",
            ),
            (r"getHeaderValue(key)", r"Read a FITS header value by keyword."),
            (
                r"setBuffer(width, height, channels, data)",
                r"Replace the whole image: data is a flat array of width*height*channels values in [0..1], plane after plane (all red, then green, then blue).",
            ),
            (r"pushUndo(label)", r"On the image of a window: store one step of the history before direct pixel edits."),
            (r"refresh()", r"On the image of a window: repaint it."),
        ],
        example: r"var img = new Image();
img.load('/path/to/image.fits');
Console.log('Size: ' + img.width + 'x' + img.height);
var s = new Stretch();
s.executeOn(img);
img.save('/path/to/output.fits');",
    },
    ApiEntry {
        name: r"Curves",
        desc: r"Non-linear tone-curve adjustment using splines.",
        ty: r"process",
        props: &[
            (r"points", r"Array of [x,y] control points."),
            (r"red", r"Array of [x,y] points for the Red channel."),
            (r"green", r"Array of [x,y] points for the Green channel."),
            (r"blue", r"Array of [x,y] points for the Blue channel."),
        ],
        methods: &[],
        example: r"var c = new Curves();
c.points = [[0,0],[0.5,0.6],[1,1]];
c.executeOn(view.image);",
    },
    ApiEntry {
        name: r"Saturation",
        desc: r"Adjusts per-hue saturation using a curve.",
        ty: r"process",
        props: &[
            (r"amount", r"Global saturation multiplier. Default: 1.0."),
            (r"bgFactor", r"Background protection factor. Default: 1.0."),
            (r"hueCenter", r"Hue center for selective mask [0..360]. Default: 0."),
            (r"hueWidth", r"Hue range width. Default: 360 (all)."),
            (r"hueSmooth", r"Hue mask edge smoothness. Default: 20."),
            (r"protect", r"Protect near-neutral colours. Default: false."),
        ],
        methods: &[],
        example: r"var s = new Saturation();
s.amount = 1.4; s.hueCenter = 200; s.hueWidth = 40;
s.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"GHS",
        desc: r"Generalised Hyperbolic Stretch - flexible non-linear histogram transform.",
        ty: r"process",
        props: &[
            (r"D", r"Stretch intensity (log₁₀ scale). Default: 0.0."),
            (r"B", r"Symmetry parameter. Default: 0.0."),
            (r"SP", r"Stretch point [0..1]. Default: 0.0."),
            (r"HP", r"Highlight protection [0..1]. Default: 1.0."),
            (r"BP", r"Black point. Default: 0.0."),
            (r"inverse", r"Inverse GHS stretch."),
            (r"applyLog", r"Apply log scaling to the stretch."),
            (r"LP", r"Shadow protection point, from 0 to SP."),
            (r"mode", r"0=Generalized hyperbolic, 1=Inverse, 2=Linear, 3=ArcSinh, 4=Inverse ArcSinh."),
            (r"colorMode", r"0=Independent channels, 1=Weighted luminance, 2=Even luminance, 3=Saturation."),
            (r"clipMode", r"0=Clip, 1=Rescale, 2=RGB blend, 3=Global rescale."),
            (r"red", r"Apply to the red channel."),
            (r"green", r"Apply to the green channel."),
            (r"blue", r"Apply to the blue channel."),
        ],
        methods: &[],
        example: r"var g = new GHS();
g.D = 5.0; g.B = 0.3; g.SP = 0.15;
g.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"Stretch",
        desc: r"Statistical auto-stretch. Computes optimal midtone and black-point from image statistics.",
        ty: r"process",
        props: &[
            (r"targetMedian", r"Target median brightness [0..1]. Default: 0.25."),
            (r"linked", r"Link RGB channels. Default: true."),
            (r"normalize", r"Normalize background level."),
            (r"applyCurves", r"Apply contrast curve after stretch."),
            (r"curvesBoost", r"Contrast boost amount."),
            (r"blackpointSigma", r"Sigma threshold for black point. Default: 5.0."),
            (r"noBlackClip", r"Prevent black point clipping."),
            (r"hdrCompress", r"Apply HDR compression."),
            (r"hdrAmount", r"Strength of HDR compression."),
            (r"hdrKnee", r"Point where HDR compression starts."),
            (r"lumaOnly", r"Apply to luminance only to preserve color."),
            (r"lumaMode", r"Luminance weights when lumaOnly is true: 0=Rec.709, 1=Rec.601, 2=Rec.2020."),
            (r"highRange", r"Enable High-Range Rescaling."),
            (r"hrPedestal", r"High-range pedestal."),
            (r"hrSoftCeilPct", r"Soft ceiling percentage."),
            (r"hrHardCeilPct", r"Hard ceiling percentage."),
            (r"hrSoftclipThreshold", r"Soft-clip threshold."),
            (r"hrSoftclipRolloff", r"Soft-clip rolloff."),
        ],
        methods: &[],
        example: r"var s = new Stretch();
s.targetMedian = 0.25; s.highRange = true;
s.executeOn(view.image);",
    },
    ApiEntry {
        name: r"PixelMath",
        desc: r"Evaluates mathematical expressions on image pixels.",
        ty: r"process",
        props: &[(r"expression", "The math expression, e.g. \"(r+g+b)/3\"."), (r"rescale", r"Rescale result to [0..1]. Default: false.")],
        methods: &[],
        example: "var pm = new PixelMath();
pm.expression = \"(r + g + b) / 3\";
pm.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"ArcsinhStretch",
        desc: r"Color-preserving non-linear stretch based on the inverse hyperbolic sine.",
        ty: r"process",
        props: &[
            (r"stretchFactor", r"Stretch strength. Default: 1.0."),
            (r"blackPoint", r"Black clipping point. Default: 0.0."),
            (r"humanLuminance", r"Perceptual luminance weighting. Default: true."),
        ],
        methods: &[],
        example: r"var a = new ArcsinhStretch();
a.stretchFactor = 100; a.blackPoint = 0.01;
a.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"HistogramStretch",
        desc: r"Traditional MTF histogram transform.",
        ty: r"process",
        props: &[
            (r"shadows", r"Shadow clip [0..1]. Default: 0.0."),
            (r"midtones", r"Midtone balance [0..1]. Default: 0.5."),
            (r"highlights", r"Highlight clip [0..1]. Default: 1.0."),
            (r"red", r"Apply to the red channel."),
            (r"green", r"Apply to the green channel."),
            (r"blue", r"Apply to the blue channel."),
        ],
        methods: &[],
        example: r"var h = new HistogramStretch();
h.midtones = 0.05;
h.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"StarStretch",
        desc: r"Specialized non-linear growth pipeline for star images.",
        ty: r"process",
        props: &[
            (r"stretchAmount", r"Growth factor. Default: 1.0."),
            (r"colorBoost", r"Saturation multiplier. Default: 1.0."),
            (r"scnr", r"Remove the green cast of the stars after the stretch."),
        ],
        methods: &[],
        example: r"var s = new StarStretch();
s.stretchAmount = 5.0;
s.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"MagentaCorrection",
        desc: r"Removes magenta halos from stars.",
        ty: r"process",
        props: &[
            (r"amount", r"Correction strength [0..1]. Default: 0.5."),
            (r"threshold", r"Minimum value to correct. Default: 0.5."),
            (r"withStarMask", r"Use internal star mask protection."),
        ],
        methods: &[],
        example: r"var m = new MagentaCorrection();
m.amount = 0.8; m.withStarMask = true;
m.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"TemperatureTint",
        desc: r"White balance adjustment via color temperature and tint.",
        ty: r"process",
        props: &[(r"temperature", r"Warm/Cool shift [-100..100]. Default: 0."), (r"tint", r"Green/Magenta shift [-100..100]. Default: 0.")],
        methods: &[],
        example: r"var t = new TemperatureTint();
t.temperature = 10;
t.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"SCNR",
        desc: r"Selective colour noise reduction - removes green noise contamination.",
        ty: r"process",
        props: &[
            (r"amount", r"Suppression strength [0..1]. Default: 1.0."),
            (r"method", r"0=Average Neutral, 1=Maximum Neutral, 2=Minimum Neutral."),
        ],
        methods: &[],
        example: r"var s = new SCNR();
s.amount = 0.8; s.method = 1;
s.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"GraXpert",
        desc: r"AI-powered background extraction and advanced noise reduction.",
        ty: r"process",
        props: &[
            (r"isDenoise", r"Whether to perform denoising instead of gradient removal."),
            (r"smoothing", r"Model smoothing level (0-1)."),
            (r"strength", r"Denoise/gradient removal strength."),
            (r"aiVersion", r"AI model version (e.g. 'v3')."),
            (r"useGpu", r"Enable GPU acceleration."),
        ],
        methods: &[],
        example: r"var gx = new GraXpert();
gx.isDenoise = true; gx.strength = 0.7;
gx.executeOn(view.image);",
    },
    ApiEntry {
        name: r"StarNet",
        desc: r"AI-powered star removal network separating stars from the background.",
        ty: r"process",
        props: &[
            (r"isLinear", r"Processing in linear space."),
            (r"generateMask", r"Also open the stars removed as the view <title>_starmask."),
            (r"stride", r"Size of the tiles StarNet++ processes at a time (16 to 2048)."),
            (r"upsample", r"Reserved: recorded, not applied."),
            (r"useGpu", r"Enable GPU acceleration."),
        ],
        methods: &[],
        example: r"var sn = new StarNet();
sn.stride = 256; sn.generateMask = true;
sn.executeOn(view.image);",
    },
    ApiEntry {
        name: r"CosmicClarity",
        desc: r"Cosmic Clarity: sharpening, denoising, super-resolution, satellite and star removal, aberration correction.",
        ty: r"process",
        props: &[
            (
                r"mode",
                r"0=Sharpen, 1=Denoise, 2=Both, 3=Super resolution, 4=Satellite removal, 5=Star removal (DarkStar), 6=Aberration correction.",
            ),
            (r"sharpenMode", r"0=Both, 1=Stellar only, 2=Non-stellar only."),
            (r"stellarAmount", r"Sharpening strength for stars."),
            (r"nonStellarAmount", r"Sharpening strength for nebulosity."),
            (r"denoiseLum", r"Luminance denoising strength."),
            (r"denoiseColor", r"Color denoising strength."),
            (r"useGpu", r"Enable GPU acceleration."),
            (r"nonStellarPSF", r"PSF size of the non-stellar sharpening, in pixels."),
            (r"separateChannelsSharpen", r"Sharpen each channel on its own."),
            (r"autoPSF", r"Measure the PSF on the image instead of using nonStellarPSF."),
            (r"denoiseMode", r"0=Full (luminance and colour), 1=Luminance only."),
            (r"separateChannelsDenoise", r"Denoise each channel on its own."),
            (r"scaleFactor", r"Super-resolution factor: 2, 3 or 4."),
        ],
        methods: &[],
        example: r"var cc = new CosmicClarity();
cc.mode = 0; cc.stellarAmount = 0.5;
cc.executeOn(view.image);",
    },
    ApiEntry {
        name: r"RAR",
        desc: r"AI-powered Aberration Remover.",
        ty: r"process",
        props: &[
            (r"modelPath", r"Path to the RAR ONNX model."),
            (r"patchSize", r"Processing patch size."),
            (r"overlap", r"Patch overlap in pixels."),
            (r"provider", r"0=CPU, 1=CUDA, 2=DirectML, 3=Auto, 4=CoreML, 5=WebGPU."),
            (r"strength", r"Kept for compatibility with older scripts: the process does not read it."),
        ],
        methods: &[],
        example: r"var rar = new RAR();
rar.overlap = 32;
rar.executeOn(view.image);",
    },
    ApiEntry {
        name: r"ChannelCombination",
        desc: r"Combine multiple grayscale images into a single RGB image.",
        ty: r"process",
        props: &[
            (r"red", r"Image ID for the red channel"),
            (r"green", r"Image ID for the green channel"),
            (r"blue", r"Image ID for the blue channel"),
            (r"lum", r"Optional Image ID for luminance channel"),
        ],
        methods: &[],
        example: r"var cc = new ChannelCombination();
cc.red = 'Image01';
cc.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"PerfectPalette",
        desc: r"Automatically combine narrowband channels into standard palettes.",
        ty: r"process",
        props: &[(r"palette", r"Target palette: 0=SHO, 1=HSO, 2=HOS, 3=HOO.")],
        methods: &[],
        example: r"var pp = new PerfectPalette();
pp.palette = 0;
pp.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"ABE",
        desc: r"Automatic Background Extraction - removes gradients from the image.",
        ty: r"process",
        props: &[
            (r"degree", r"Polynomial degree (0-10)."),
            (r"samples", r"Number of samples to generate."),
            (r"down", r"Downsampling factor for calculation."),
            (r"patch", r"Sample patch size in pixels."),
            (r"rbf", r"Use Radial Basis Function model."),
            (r"smooth", r"Model smoothness (0-1)."),
            (r"normalize", r"Normalize final result."),
        ],
        methods: &[],
        example: r"var p = new ABE();
p.degree = 2;
p.samples = 100;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"CBE",
        desc: r"Catalog Background Extraction.",
        ty: r"process",
        props: &[
            (r"survey", r"HiPS survey name (e.g., 'DSS2/color')."),
            (r"scale", r"Blur scale for smoothing."),
            (r"protectStars", r"Whether to protect detected stars."),
            (r"gradientMap", r"Whether to return the gradient map instead."),
        ],
        methods: &[],
        example: r"var p = new CBE();
p.survey = 'DSS2/color';
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"PCC",
        desc: r"Photometric Color Calibration using plate-solved star data.",
        ty: r"process",
        props: &[(
            r"neutralizeBackground",
            r"Kept for compatibility with older scripts: the background is always neutralised against its mean.",
        )],
        methods: &[],
        example: r"var p = new PCC();
p.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"SPCC",
        desc: r"Spectrophotometric Color Calibration.",
        ty: r"process",
        props: &[
            (r"whiteRef", r"White reference (e.g., 'G2V', 'A0V')."),
            (r"rFilter", r"Red filter name."),
            (r"gFilter", r"Green filter name."),
            (r"bFilter", r"Blue filter name."),
            (r"sensor", r"Sensor QE curve name."),
            (r"lpFilter1", r"First light pollution filter."),
            (r"lpFilter2", r"Second light pollution filter."),
            (r"bgMethod", r"'Simple' or 'Weighted' background neutralization."),
            (r"filter", r"Filter of the colour camera (OSC), as named in the database; '(None)' for none."),
            (r"lpFilter", r"Light-pollution filter of the colour camera; '(None)' for none."),
            (r"sepThreshold", r"Kept for compatibility with older scripts: the stars come from the catalogue."),
            (r"maxStars", r"Kept for compatibility with older scripts: the stars come from the catalogue."),
            (r"gaiaFallback", r"Kept for compatibility with older scripts: the catalogue is chosen by the engine."),
            (r"useFullMatrix", r"Fit the full 3x3 colour matrix instead of three channel factors."),
            (r"linearMode", r"Kept for compatibility with older scripts: the calibration is always linear."),
            (r"runGradient", r"Also remove the colour gradient over the field."),
            (r"gradientMethod", r"Degree of the gradient surface when runGradient is true: poly2 or poly3."),
        ],
        methods: &[],
        example: r"var p = new SPCC();
p.whiteRef = 'G2V';
p.rFilter = 'Antlia Red';
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"BackgroundNeutralization",
        desc: r"Neutralize the background to a flat neutral grey.",
        ty: r"process",
        props: &[
            (r"left", r"Left coordinate of neutrality ROI."),
            (r"top", r"Top coordinate of neutrality ROI."),
            (r"width", r"Width of neutrality ROI."),
            (r"height", r"Height of neutrality ROI."),
        ],
        methods: &[],
        example: r"var p = new BackgroundNeutralization();
p.left = 0; p.top = 0;
p.width = 100; p.height = 100;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"SelectiveColor",
        desc: r"Hue-targeted colour adjustment.",
        ty: r"process",
        props: &[
            (r"hueStart", r"Start of hue range (0-360)."),
            (r"hueEnd", r"End of hue range (0-360)."),
            (r"smoothness", r"Smoothness of range edges."),
            (r"minChroma", r"Minimum chroma threshold."),
            (r"intensity", r"Adjustment intensity."),
            (r"invert", r"Invert the mask."),
            (r"cyan", r"Cyan adjustment."),
            (r"magenta", r"Magenta adjustment."),
            (r"yellow", r"Yellow adjustment."),
            (r"red", r"Red adjustment."),
            (r"green", r"Green adjustment."),
            (r"blue", r"Blue adjustment."),
            (r"luminance", r"Luminance adjustment."),
            (r"saturation", r"Saturation adjustment."),
            (r"contrast", r"Contrast adjustment."),
        ],
        methods: &[],
        example: r"var p = new SelectiveColor();
p.hueStart = 0; p.hueEnd = 30;
p.red = 10; p.saturation = 20;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"AberrationInspector",
        desc: r"Analyse star shapes across the field for optical aberrations.",
        ty: r"process",
        props: &[(r"gridSize", r"Number of regions along one side (e.g., 3 for 3x3)."), (r"cropSize", r"Size of each crop in pixels.")],
        methods: &[],
        example: r"var p = new AberrationInspector();
p.gridSize = 3; p.cropSize = 256;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"AlignChannels",
        desc: r"Align R/G/B channels to correct chromatic shift.",
        ty: r"process",
        props: &[
            (r"referenceChannel", r"Reference channel (0=R, 1=G, 2=B). Default: 1."),
            (r"method", r"Kept for compatibility with older scripts: the channels are registered on stars."),
            (r"upscale", r"Kept for compatibility with older scripts: the process does not read it."),
        ],
        methods: &[],
        example: r"var p = new AlignChannels();
p.method = 0; p.referenceChannel = 1;
p.executeOn(view.image);
view.refresh();",
    },
    ApiEntry {
        name: r"ExtractLuminance",
        desc: r"Extract the luminance channel from an RGB image.",
        ty: r"process",
        props: &[
            (r"method", r"0=Rec.709, 1=Rec.601, 2=Rec.2020, 3=Average, 4=Max, 5=Median, 6=SNR weights, 7=Custom weights."),
            (r"weightR", r"Relative weight for Red channel."),
            (r"weightG", r"Relative weight for Green channel."),
            (r"weightB", r"Relative weight for Blue channel."),
        ],
        methods: &[],
        example: r"var p = new ExtractLuminance();
p.method = 0;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"RecombineLuminance",
        desc: r"Recombine a luminance image with an RGB image.",
        ty: r"process",
        props: &[
            (r"luminanceSource", r"Name of the image to use as luminance."),
            (r"colorSpace", r"Color space: 0=HSL, 1=HSV, 2=CIE L*a*b*."),
            (r"blend", r"Blending opacity (0-100)."),
        ],
        methods: &[],
        example: r"var p = new RecombineLuminance();
p.luminanceSource = 'Lum';
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"StarRecomposition",
        desc: r"Recompose separated stars back into the image.",
        ty: r"process",
        props: &[(r"starLayer", r"Name of the image containing only stars."), (r"stretch", r"Amount of stretch to apply to stars.")],
        methods: &[],
        example: r"var p = new StarRecomposition();
p.starLayer = 'Stars';
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"ImageBlending",
        desc: r"Blend two images together with a configurable mode.",
        ty: r"process",
        props: &[
            (r"topImage", r"Name of the image to blend on top."),
            (r"mode", r"0=Normal, 1=Multiply, 2=Screen, 3=Overlay, 4=Add, 5=Subtract, 6=Difference, 7=Soft light, 8=Hard light."),
            (r"opacity", r"Blending opacity (0-100)."),
            (r"lowRange", r"Shadow protection range."),
            (r"highRange", r"Highlight protection range."),
            (r"feather", r"Mask feathering."),
            (r"targetChannel", r"0=Red, 1=Green, 2=Blue, 3=All channels."),
        ],
        methods: &[],
        example: r"var p = new ImageBlending();
p.mode = 4; p.opacity = 50;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"Debayer",
        desc: r"Debayer (demosaic) a raw Bayer-pattern image to RGB.",
        ty: r"process",
        props: &[
            (r"pattern", r"Bayer pattern string ('RGGB', 'BGGR', 'GRBG', 'GBRG')."),
            (r"method", r"0=Bilinear, 1=VNG, 2=AHD, 3=PPG, 4=Edge-aware."),
        ],
        methods: &[],
        example: r"var p = new Debayer();
p.pattern = 'RGGB'; p.method = 1;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"ContinuumSubtraction",
        desc: r"Subtract broadband continuum from a narrowband image.",
        ty: r"process",
        props: &[
            (r"continuumSource", r"Name of the broadband image."),
            (r"redFactor", r"Red channel scaling factor."),
            (r"greenFactor", r"Green channel scaling factor."),
            (r"blueFactor", r"Blue channel scaling factor."),
        ],
        methods: &[],
        example: r"var p = new ContinuumSubtraction();
p.continuumSource = 'Stars';
p.redFactor = 0.8;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"NarrowbandNormalization",
        desc: r"Normalize narrowband channel intensities.",
        ty: r"process",
        props: &[
            (r"scenario", r"0=SHO, 1=HSO, 2=HOS, 3=HOO."),
            (r"mode", r"0=Linear, 1=Non-linear."),
            (r"shadowBoost", r"Boost shadow contrast."),
            (r"highlights", r"Highlight compression."),
        ],
        methods: &[],
        example: r"var p = new NarrowbandNormalization();
p.scenario = 0;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"NBtoRGBStars",
        desc: r"Map narrowband data into RGB star colours.",
        ty: r"process",
        props: &[
            (r"haPath", r"Path to H-alpha star mask."),
            (r"oiiiPath", r"Path to OIII star mask."),
            (r"siiPath", r"Path to SII star mask."),
            (r"ratio", r"Narrowband to RGB ratio."),
            (r"stretch", r"Star stretch factor."),
            (r"saturation", r"Star saturation boost."),
        ],
        methods: &[],
        example: r"var p = new NBtoRGBStars();
p.ratio = 0.5;
p.saturation = 1.2;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"PlateSolving",
        desc: r"Astrometric plate-solving to embed WCS coordinates.",
        ty: r"process",
        props: &[
            (r"raHint", r"Approximate RA (degrees)."),
            (r"decHint", r"Approximate Dec (degrees)."),
            (r"radius", r"Search radius (degrees)."),
            (r"pixelScale", r"Image scale (arcsec/pixel)."),
        ],
        methods: &[],
        example: r"var p = new PlateSolving();
p.raHint = 280.0; p.decHint = 40.0;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"Binning",
        desc: r"Bin pixels to reduce resolution and increase SNR.",
        ty: r"process",
        props: &[
            (r"factor", r"Binning factor (2=2x2, 3=3x3, etc.)."),
            (r"method", r"Kept for compatibility with older scripts: binning always averages."),
        ],
        methods: &[],
        example: r"var p = new Binning();
p.factor = 2;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"Upscale",
        desc: r"Resample the image to a new size.",
        ty: r"process",
        props: &[(r"factor", r"Scaling factor (0.3 to 5)."), (r"method", r"0=Nearest, 1=Bilinear, 2=Bicubic, 3=Lanczos4.")],
        methods: &[],
        example: r"var p = new Upscale();
p.factor = 2;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"StarAnalysis",
        desc: r"Detect and measure stars: FWHM, eccentricity, flux.",
        ty: r"process",
        props: &[(r"threshold", r"Detection threshold (0.001-1.0).")],
        methods: &[],
        example: r"var p = new StarAnalysis();
p.threshold = 0.05;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"WavescaleHDR",
        desc: r"Wavelet-based HDR compression for nebula detail.",
        ty: r"process",
        props: &[(r"layers", r"Number of wavelet layers (1-6)."), (r"amount", r"Compression strength (0-1.0).")],
        methods: &[],
        example: r"var p = new WavescaleHDR();
p.layers = 5; p.amount = 0.5;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"Clahe",
        desc: r"Contrast-Limited Adaptive Histogram Equalisation.",
        ty: r"process",
        props: &[
            (r"clipLimit", r"Contrast limiting factor (1-10)."),
            (r"gridSize", r"Size of tiles for local EQ (8-64)."),
            (r"opacity", r"Blending opacity (0-100)."),
        ],
        methods: &[],
        example: r"var p = new Clahe();
p.clipLimit = 2.0; p.gridSize = 16;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"StarHaloRemoval",
        desc: r"Reduce halos around bright stars.",
        ty: r"process",
        props: &[
            (r"radius", r"Maximum halo radius."),
            (r"strength", r"Removal strength."),
            (r"threshold", r"Luminance threshold for stars."),
        ],
        methods: &[],
        example: r"var p = new StarHaloRemoval();
p.radius = 50;
p.strength = 1.0;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"Morphology",
        desc: r"Morphological operations: erosion, dilation, opening, closing, gradients, top-hats.",
        ty: r"process",
        props: &[
            (r"operation", r"0=Erode, 1=Dilate, 2=Open, 3=Close, 4=Gradient, 5=TopHat, 6=BlackHat."),
            (r"kernelSize", r"Size of the structuring element (3, 5, 7, ...)."),
            (r"iterations", r"Number of times to apply."),
        ],
        methods: &[],
        example: r"var p = new Morphology();
p.operation = 1; p.kernelSize = 3;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"MultiscaleDecomp",
        desc: r"Multi-scale wavelet decomposition and reconstruction.",
        ty: r"process",
        props: &[(r"layers", r"Number of layers (1-8)."), (r"detailAmount", r"Scaling factor for details.")],
        methods: &[],
        example: r"var p = new MultiscaleDecomp();
p.layers = 5;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"BlinkComparator",
        desc: r"Visual blink comparison between two images.",
        ty: r"process",
        props: &[
            (r"secondImage", r"Name of the image to blink against."),
            (r"mode", r"0=Difference, 1=Absolute difference."),
            (r"gain", r"Gain applied to the difference image."),
        ],
        methods: &[],
        example: r"var p = new BlinkComparator();
p.secondImage = 'Reference';
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"WCSMosaic",
        desc: r"WCS-aligned mosaic of plate-solved frames. This class belongs to its window (Process, Astrometry & Photometry, WCS Mosaic Builder): executeOn says so. Scripts build mosaics with the tool wcs_mosaic_builder.",
        ty: r"process",
        props: &[
            (r"secondImage", r"The second plate-solved image (a window or its id)."),
            (r"featherRadius", r"Width of the feathered seam, in pixels."),
        ],
        methods: &[],
        example: r"// Two or more plate-solved files, one mosaic:
Tools.run('wcs_mosaic_builder', { files: 'C:\\data\\a.fit C:\\data\\b.fit', out: 'C:\\data\\mosaic.fit' });",
    },
    ApiEntry {
        name: r"AstroSpike",
        desc: r"Add synthetic diffraction spikes to bright stars.",
        ty: r"process",
        props: &[
            (r"quantity", r"Number of spikes (usually 4)."),
            (r"angle", r"Rotation angle (degrees)."),
            (r"length", r"Length of spikes."),
            (r"spikeWidth", r"Thickness of spikes."),
            (r"globalScale", r"Overall scaling factor."),
            (r"intensity", r"Brightness of spikes."),
            (r"colorSaturation", r"Saturation of the spike colours taken from the stars."),
            (r"hueShift", r"Hue shift of the spikes, in degrees."),
            (r"secondaryIntensity", r"Brightness of the secondary spikes (0: none)."),
            (r"secondaryLength", r"Length of the secondary spikes, in pixels."),
            (r"secondaryOffset", r"Angle of the secondary spikes from the main ones, in degrees."),
            (r"enableHalo", r"Add a halo around the stars."),
            (r"haloIntensity", r"Brightness of the halo."),
            (r"haloScale", r"Size of the halo relative to the star."),
        ],
        methods: &[],
        example: r"var p = new AstroSpike();
p.quantity = 4; p.length = 100;
p.executeOn(view.image);",
    },
    ApiEntry {
        name: r"CropRotate",
        desc: r"Crop and rotate the image.",
        ty: r"process",
        props: &[
            (r"left", r"Left crop boundary."),
            (r"top", r"Top crop boundary."),
            (r"width", r"Target width."),
            (r"height", r"Target height."),
            (r"angle", r"Rotation angle (degrees)."),
        ],
        methods: &[],
        example: r"var p = new CropRotate();
p.angle = 90.0;
p.executeOn(view.image);",
    },
];

/// Example templates shown in the Script combo (the reference ScriptConsoleWidget).
/// The example scripts of the Scripts combo (`JS-Scripts/` of the repository), built in so they
/// are there in every install; a file of the same name in a JS-Scripts folder on disk wins.
pub const EXAMPLE_SCRIPTS: &[(&str, &str)] = &[
    ("Auto_Stretch_Workflow.js", include_str!("../../../JS-Scripts/Auto_Stretch_Workflow.js")),
    ("Background_And_Color.js", include_str!("../../../JS-Scripts/Background_And_Color.js")),
    ("Image_Report.js", include_str!("../../../JS-Scripts/Image_Report.js")),
    ("Interactive_Arcsinh_Preview.js", include_str!("../../../JS-Scripts/Interactive_Arcsinh_Preview.js")),
    ("MTF_HistogramTool.js", include_str!("../../../JS-Scripts/MTF_HistogramTool.js")),
    ("Narrowband_Combine.js", include_str!("../../../JS-Scripts/Narrowband_Combine.js")),
    ("Process_Copy_And_Save.js", include_str!("../../../JS-Scripts/Process_Copy_And_Save.js")),
    ("Tools_Explorer.js", include_str!("../../../JS-Scripts/Tools_Explorer.js")),
];

pub const TEMPLATES: &[(&str, &str)] = &[
    (
        r"Basic Processing",
        "// Basic Image Processing Pipeline
// Applies stretch + saturation + SCNR to the active image.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;
    Console.log(\"Processing: \" + view.title);
    Console.log(\"Size: \" + img.width + \"x\" + img.height);

    // Auto-stretch
    var stretch = new Stretch();
    stretch.targetMedian = 0.25;
    stretch.linked = true;
    stretch.executeOn(img);
    Console.log(\"Stretch applied.\");

    // Boost saturation
    var sat = new Saturation();
    sat.amount = 1.3;
    sat.executeOn(img);
    Console.log(\"Saturation boosted.\");

    // Remove green cast
    var scnr = new SCNR();
    scnr.amount = 0.5;
    scnr.executeOn(img);
    Console.log(\"SCNR applied.\");

    view.refresh();
    Console.log(\"Done!\");
}
",
    ),
    (
        r"Curves Adjustment",
        "// Curves Adjustment
// Apply a custom tone curve to the active image.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;

    var curves = new Curves();
    curves.points = [
        [0.0, 0.0],    // Black point
        [0.15, 0.10],  // Shadows (darken slightly)
        [0.50, 0.55],  // Midtones (brighten slightly)
        [0.85, 0.92],  // Highlights (boost)
        [1.0, 1.0]     // White point
    ];
    curves.red = true;
    curves.green = true;
    curves.blue = true;

    curves.executeOn(img);
    view.refresh();
    Console.log(\"Curves applied!\");
}
",
    ),
    (
        r"GHS Stretch",
        "// Generalized Hyperbolic Stretch
// Non-linear stretch with fine control over shadows/highlights.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;

    var ghs = new GHS();
    ghs.D = 5.0;    // Stretch factor
    ghs.B = 0.25;   // Local intensity
    ghs.SP = 0.15;  // Symmetry point
    ghs.LP = 0.0;   // Shadow protection
    ghs.HP = 1.0;   // Highlight protection
    ghs.mode = 0;   // Generalized Hyperbolic

    ghs.executeOn(img);
    view.refresh();
    Console.log(\"GHS stretch applied!\");
}
",
    ),
    (
        r"PixelMath: Channel Mix",
        "// PixelMath - Channel Arithmetic
// Combine channels or apply math expressions to pixels.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;
    var pm = new PixelMath();

    // Example: Average of RGB channels (Grayscale)
    pm.expression = \"(r + g + b) / 3\";
    pm.rescale = true;

    pm.executeOn(img);
    view.refresh();
    Console.log(\"PixelMath applied!\");
}
",
    ),
    (
        r"PixelMath: Image Reference",
        "// PixelMath - Cross-Image Operation
// Reference another image window using variable IDs.

var views = App.windows();
if (views.length < 2) {
    Console.error(\"This script requires at least two open images.\");
} else {
    var target = views[0]; // First window
    var source = views[1]; // Second window

    var pm = new PixelMath();
    pm.setReference(\"I1\", source.image);
    pm.expression = \"(r + I1.r) / 2\"; // Average target with source

    pm.executeOn(target.image);
    target.refresh();
    Console.log(\"Merged \" + source.title + \" into \" + target.title);
}
",
    ),
    (
        r"Arcsinh Stretch",
        "// Color-Preserving Stretch
// Uses Arcsinh to boost signal without saturating colors.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;
    var as = new ArcsinhStretch();

    as.stretchFactor = 100.0;
    as.blackPoint = 0.005;
    as.humanLuminance = true;

    as.executeOn(img);
    view.refresh();
    Console.log(\"Arcsinh stretch applied!\");
}
",
    ),
    (
        r"Histogram Stretch",
        "// Manual Histogram Transformation
// Apply MTF-based stretching with shadows/midtones control.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;
    var hs = new HistogramStretch();

    hs.midtones = 0.05;  // Strong stretch
    hs.shadows  = 0.001; // Slight black clipping

    hs.executeOn(img);
    view.refresh();
    Console.log(\"Histogram stretch applied!\");
}
",
    ),
    (
        r"Star Expansion",
        "// Dedicated Star Tool
// Enhance star presence and color.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;
    var ss = new StarStretch();

    ss.stretchAmount = 3.5;
    ss.colorBoost    = 1.15;
    ss.scnr          = true; // Remove green halos

    ss.executeOn(img);
    view.refresh();
    Console.log(\"Star expansion complete!\");
}
",
    ),
    (
        r"Fix Highlights & Color",
        "// Magenta Halo Removal & WB Correction
// Clean up artifacts and adjust temperature.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;

    // 1. Remove magenta stars
    var mc = new MagentaCorrection();
    mc.amount = 0.8;
    mc.executeOn(img);

    // 2. Adjust Temperature (Warm it up)
    var tt = new TemperatureTint();
    tt.temperature = 15;
    tt.executeOn(img);

    view.refresh();
    Console.log(\"Corrections applied!\");
}
",
    ),
    (
        r"Image Info",
        "// Image Information
// Display statistics about the active image.

var view = App.activeWindow();
if (!view) {
    Console.error(\"No image open!\");
} else {
    var img = view.image;
    Console.log(\"=== Image Info ===\");
    Console.log(\"Title:    \" + view.title);
    Console.log(\"Size:     \" + img.width + \" x \" + img.height);
    Console.log(\"Channels: \" + img.channels);
",
    ),
    (
        r"Batch All Windows",
        "// Batch Processing
// Apply the same process to all open image windows.

var views = App.windows();
Console.log(\"Processing \" + views.length + \" images...\");

for (var i = 0; i < views.length; i++) {
    var view = views[i];
    var img = view.image;

    Console.log(\"[\" + (i+1) + \"/\" + views.length + \"] \" + view.title);

    // Apply your processing here:
    var sat = new Saturation();
    sat.amount = 1.2;
    sat.executeOn(img);

    view.refresh();
}

Console.log(\"Batch processing complete!\");
",
    ),
    (
        r"AI: Star Removal & Denoise",
        "// AI Image Processing
// Extracts background, removes noise, and separates stars.

var view = App.activeWindow();
if (!view) { Console.error(\"No image open!\"); }
else {
    var img = view.image;

    // 1. Denoise
    Console.log(\"Running Cosmic Clarity...\");
    var cc = new CosmicClarity();
    cc.mode = 1; // Denoise
    cc.executeOn(img);
    view.refresh();

    // 2. Extract Background
    Console.log(\"Running GraXpert...\");
    var gx = new GraXpert();
    gx.operation = 0; // Extraction
    gx.tolerance = 1.5;
    gx.executeOn(img);
    view.refresh();

    // 3. Remove Stars
    Console.log(\"Running StarNet...\");
    var sn = new StarNet();
    sn.executeOn(img);
    view.refresh();

    Console.log(\"AI processing completed!\");
}
",
    ),
    (
        r"Linear: Background Extraction (ABE)",
        "// Automatic Background Extraction (ABE)
// Removes complex gradients from linear images.

var view = App.activeWindow();
if (view) {
    var abe = new ABE();
    abe.degree = 4;        // Polynomial degree
    abe.samples = 20;      // Number of sample regions
    abe.normalize = true;  // Normalize result
    
    Console.log(\"Running ABE (degree \" + abe.degree + \")...\");
    abe.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Color: Selective Range Masking",
        "// Selective Color Masking
// Targets specific hues for color correction.

var view = App.activeWindow();
if (view) {
    var sc = new SelectiveColor();
    sc.hueStart = 0;   // Start hue (Red = 0)
    sc.hueEnd = 40;    // End hue
    sc.red = 15;       // Increase red intensity
    sc.saturation = 20; // Increase saturation
    
    Console.log(\"Applying selective adjustment to red tones...\");
    sc.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Raw: Debayer Image",
        "// Debayer (Demosaic)
// Converts raw Bayer-pattern images to RGB.

var view = App.activeWindow();
if (view) {
    var db = new Debayer();
    db.pattern = 0; // 0=RGGB, 1=BGGR, 2=GRBG, 3=GBRG
    db.method = 1;  // 1=VNG (high quality)
    
    Console.log(\"Debayering image with VNG method...\");
    db.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Stars: Morphological Reduction",
        "// Morphological Star Reduction
// Uses erosion to slightly shrink stars.

var view = App.activeWindow();
if (view) {
    var morph = new Morphology();
    morph.operation = 0;  // 0=Erosion
    morph.kernelSize = 3; // 3x3 kernel
    morph.iterations = 1; 
    
    Console.log(\"Shrinking stars via morphological erosion...\");
    morph.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Detail: Local Contrast (CLAHE)",
        "// Contrast-Limited Adaptive Histogram Equalisation
// Boosts local contrast in faint nebulosity.

var view = App.activeWindow();
if (view) {
    var cl = new Clahe();
    cl.clipLimit = 2.0; 
    cl.gridSize = 16;   
    cl.opacity = 60;    // Blend strength
    
    Console.log(\"Enhancing local contrast with CLAHE...\");
    cl.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Utility: Crop and Rotate",
        "// Geometric Transformation
// Crops the image and rotates it.

var view = App.activeWindow();
if (view) {
    var cr = new CropRotate();
    cr.left = 100; cr.top = 100;
    cr.width = view.image.width - 200;
    cr.height = view.image.height - 200;
    cr.angle = 90.0;
    
    Console.log(\"Cropping and rotating 90 degrees...\");
    cr.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Detail: Wavelet HDR Compression",
        "// Wavelet-based HDR Compression
// Compresses dynamic range to reveal details in bright areas.

var view = App.activeWindow();
if (view) {
    var hdr = new WavescaleHDR();
    hdr.layers = 5;
    hdr.amount = 0.5;
    
    Console.log(\"Applying 5-layer Wavelet HDR...\");
    hdr.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Effects: Diffraction Spikes",
        "// Star Diffraction Spikes
// Adds artistic spikes to bright stars.

var view = App.activeWindow();
if (view) {
    var asp = new AstroSpike();
    asp.quantity = 4;
    asp.length = 150;
    asp.intensity = 0.8;
    
    Console.log(\"Adding synthetic diffraction spikes...\");
    asp.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Stars: Halo Removal",
        "// Bright Star Halo Removal
// Desaturates and darkens halos around major stars.

var view = App.activeWindow();
if (view) {
    var hr = new StarHaloRemoval();
    hr.radius = 60;
    hr.strength = 1.0;
    
    Console.log(\"Cleaning star halos (radius 60)...\");
    hr.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Utility: Image Blending",
        "// Image Blending
// Blends a top image onto the current image.

var view = App.activeWindow();
if (view) {
    var bl = new ImageBlending();
    bl.topImage = \"StarsOnly\"; // Name of target image
    bl.mode = 4;                // 4=Add mode
    bl.opacity = 100;
    
    Console.log(\"Adding 'StarsOnly' image to background...\");
    bl.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"workflow: L-RGB Process",
        "// L-RGB Workflow
// Extract L -> process -> Recombine with color.

var view = App.activeWindow();
if (view) {
    // 1. Extract L
    Console.log(\"Extracting luminance...\");
    var ex = new ExtractLuminance();
    ex.executeOn(view.image);
    
    // Note: Recombination usually needs two images.
    // This shows the object setup.
    var rec = new RecombineLuminance();
    rec.luminanceSource = \"extracted_L\";
    rec.colorSpace = 0; // Lab
    // rec.executeOn(target_image);
}
",
    ),
    (
        r"Linear: Plate Solving Hint",
        "// WCS Plate Solving
// Solves the image field coordinates.

var view = App.activeWindow();
if (view) {
    var ps = new PlateSolving();
    ps.raHint = 280.5; 
    ps.decHint = -12.4;
    ps.radius = 2.0;
    
    Console.log(\"Starting plate solver with hint [280.5, -12.4]...\");
    ps.executeOn(view.image);
}
",
    ),
    (
        r"Workflow: SHO Normalization",
        "// Narrowband Normalization
// Balances SHO channels and boosts SNR.

var view = App.activeWindow();
if (view) {
    var nb = new NarrowbandNormalization();
    nb.scenario = 0; // SHO
    nb.mode = 1;     // Relentless stretch
    
    Console.log(\"Normalizing SHO palette...\");
    nb.executeOn(view.image);
    view.refresh();
}
",
    ),
    (
        r"Advanced: Custom Script Dialog",
        "// Custom Tool UI
// Creates a GUI with a slider linked to a process.

var dialog = new Dialog();
dialog.title = \"My Script Tool\";

var label = dialog.addLabel(\"Stretch Intensity:\");
var slider = dialog.addSlider(0, 100, 25);

dialog.addOkButton();
dialog.addCancelButton();

if (dialog.execute()) {
    Console.log(\"Running stretch with intensity: \" + slider.value);
    var s = new Stretch();
    s.targetMedian = slider.value / 1000.0;
    s.executeOn(App.activeWindow().image);
    App.activeWindow().refresh();
}
",
    ),
    (
        r"Detail: Multi-scale Decomposition",
        "// Wavelet Decomposition
// Enhances details across multiple size scales.

var view = App.activeWindow();
if (view) {
    var dec = new MultiscaleDecomp();
    dec.layers = 5;
    dec.detailAmount = 1.2;
    
    Console.log(\"Enhancing 5 wavelet scales...\");
    dec.executeOn(view.image);
    view.refresh();
}
",
    ),
];

/// The first page of the API Reference: how a script works, in a few paragraphs.
pub const QUICK_START: &[&str] = &[
    "Scripts are JavaScript run on a worker: the interface keeps answering, Stop ends a script, and every log line appears in the console below the editor.",
    "App.activeWindow() is the image in front, App.windows() every open image; view.image reads and writes its pixels (getPixel, setPixel, getStatistics, computeHistogram).",
    "Every tool of AstroT is a Tool: new Tool(name) has the parameters of its window, executeOn(view) runs it as Apply does, and Tools.params(name) describes them.",
    "The processes of the scripting API (Curves, GHS, Stretch, ...) run unchanged, so existing scripts keep working; App.run(line) runs any command line of the console.",
    "Each tool run is one step of the history of the image: App.undo() and App.redo() move through it, view.pushUndo(name) marks a step before setPixel edits.",
    "Dialog, the sizers and the controls build windows of their own; the handlers (onClick, onValueChanged, ...) run while the window is open and their changes show at once.",
];

/// The example of the quick start.
pub const QUICK_START_EXAMPLE: &str = r"var view = App.activeWindow();
if (!view) { Console.error('Open an image first.'); }
else {
  var s = new Tool('stat_stretch');      // Auto Stretch with the defaults of its window
  s.target = 0.2;
  s.executeOn(view);
  Tools.run('saturation', { amount: 1.3 }, view);
  Console.log('Median after: ' + view.image.medians().join(', '));
}";

/// The name of a property type of [`Prop`] (`Q_PROPERTY` code).
pub fn type_name(ty: &str) -> &'static str {
    match ty {
        "D" => "number",
        "I" => "integer",
        "B" => "boolean",
        "q" => "image",
        "L" => "list",
        _ => "text",
    }
}

/// The type, the range (or the options) and the default of a parameter of a tool, as text.
pub fn param_cells(p: &astrot_engine::Param) -> (&'static str, String, String) {
    use astrot_engine::ParamKind as K;
    let num = |x: f64| {
        let x = clean_f64(x);
        if x.fract() == 0.0 && x.abs() < 1e15 { format!("{}", x as i64) } else { format!("{x}") }
    };
    match p.kind {
        K::Float { min, max, default, .. } => ("number", format!("{} .. {}", num(min), num(max)), num(default)),
        K::Int { min, max, default } => ("integer", format!("{min} .. {max}"), default.to_string()),
        K::Bool { default } => ("boolean", "true | false".into(), default.to_string()),
        K::Choice { options, default } => {
            ("choice", options.iter().map(|(v, _)| format!("'{v}'")).collect::<Vec<_>>().join(" | "), format!("'{default}'"))
        }
        K::IntChoice { options, default } => {
            ("choice", options.iter().map(|(v, l)| format!("{v} ({l})")).collect::<Vec<_>>().join(", "), default.to_string())
        }
        K::Text { default, .. } => ("text", String::new(), format!("'{default}'")),
        K::View { optional } => ("image", if optional { "optional".into() } else { String::new() }, String::new()),
        K::Path { optional } => ("file", if optional { "optional".into() } else { String::new() }, "''".into()),
        K::Info { .. } => ("info", String::new(), String::new()),
    }
}

/// A ready example for a tool: `Tools.run` with its first parameters at their defaults.
pub fn tool_example(spec: &astrot_engine::CommandSpec) -> String {
    use astrot_engine::ParamKind as K;
    let mut values = Vec::new();
    for p in spec.params.iter().take(3) {
        let v = match p.kind {
            K::Float { default, .. } => format!("{}", clean_f64(default)),
            K::Int { default, .. } => default.to_string(),
            K::Bool { default } => default.to_string(),
            K::Choice { default, .. } => format!("'{default}'"),
            K::IntChoice { default, .. } => default.to_string(),
            K::Text { default, .. } => format!("'{}'", default.replace('\'', "\\'")),
            K::View { .. } => "App.windows()[1]".into(),
            K::Path { .. } => r"'C:\\path\\file.fit'".into(),
            K::Info { .. } => continue,
        };
        values.push(format!("{}: {v}", p.key));
    }
    format!("Tools.run('{}', {{ {} }}, App.activeWindow());", spec.name, values.join(", "))
}

/// A property description without its "Default: x." sentence (in any language of the
/// interface), for the tables that show the default in a column of its own.
pub fn without_default(text: &str) -> String {
    let mut out = text.to_string();
    for marker in ["Default:", "Por defecto:", "Par défaut :", "Standard:"] {
        if let Some(i) = out.find(marker) {
            let rest = &out[i + marker.len()..];
            // The sentence ends at the first ". " (or the end of the text).
            let end = rest.find(". ").map(|j| i + marker.len() + j + 2).unwrap_or(out.len());
            out.replace_range(i..end, "");
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod without_default_tests {
    #[test]
    fn the_default_sentence_goes_and_the_rest_stays() {
        assert_eq!(super::without_default("Hue mask edge smoothness. Default: 20."), "Hue mask edge smoothness.");
        assert_eq!(
            super::without_default("Midtone balance [0..1]. Default: 0.5. Used in mode 2."),
            "Midtone balance [0..1]. Used in mode 2."
        );
        assert_eq!(super::without_default("Fattore. Default: 1.0."), "Fattore.");
        assert_eq!(super::without_default("Facteur. Par défaut : 1.0."), "Facteur.");
        assert_eq!(super::without_default("No default here."), "No default here.");
    }
}

/// A number that went through `f32` (0.8999999761581421) written back as the decimal it was
/// typed as (0.9); any other number stays as it is.
pub fn clean_f64(x: f64) -> f64 {
    if x.is_finite() && f64::from(x as f32) == x { format!("{}", x as f32).parse().unwrap_or(x) } else { x }
}

/// [`clean_f64`] over every number of a JSON value.
pub fn clean_json_numbers(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Number(n) if !n.is_i64() && !n.is_u64() => {
            if let Some(c) = n.as_f64().map(clean_f64).and_then(serde_json::Number::from_f64) {
                *n = c;
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(clean_json_numbers),
        serde_json::Value::Object(m) => m.values_mut().for_each(clean_json_numbers),
        _ => {}
    }
}

#[cfg(test)]
mod clean_number_tests {
    #[test]
    fn numbers_that_went_through_f32_come_back_as_typed() {
        assert_eq!(super::clean_f64(f64::from(0.9f32)), 0.9);
        assert_eq!(super::clean_f64(f64::from(0.1f32)), 0.1);
        assert_eq!(super::clean_f64(0.123456789012), 0.123456789012);
        let mut v = serde_json::json!({"a": f64::from(0.9f32), "b": [f64::from(0.1f32), 3], "c": "x"});
        super::clean_json_numbers(&mut v);
        assert_eq!(v, serde_json::json!({"a": 0.9, "b": [0.1, 3], "c": "x"}));
    }
}
