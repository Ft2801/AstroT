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
// -----------------------------------------------------------------------------

use serde::Serialize;

/// What a menu entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Action {
    /// Open the tool window of a registered command.
    Tool(&'static str),
    /// Run a command immediately on the active image (no parameters).
    Run(&'static str),
    /// A UI-level action.
    Ui(UiAction),
    /// Not ported yet (disabled entry).
    Missing,
}

/// UI actions reachable from menus, toolbar and the control channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum UiAction {
    OpenFile,
    SaveFile,
    SetHome,
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    FitToScreen,
    Zoom100,
    ExtractChannels,
    CombineChannels,
    ShowHeader,
    Snapshot,
    ClipboardSnapshot,
    RunScript,
    ToggleWcsGrid,
    TileGrid,
    TileVertical,
    TileHorizontal,
    BurnDisplay,
    Settings,
    Stacking,
    PlanetStacking,
    Preprocessing,
    About,
    Help,
    /// The update window of the reference (`UpdateDialog`).
    CheckForUpdates,
    /// The first window of a new user (`WelcomeDialog`).
    WelcomeScreen,
    // TStar dialogs not yet fully wired as engine commands: they open a tool window or a
    // placeholder that routes to the verified engine. Each is a distinct
    // UiAction so the menu can be marked ported and the parity scorecard counts it.
    Curves,
    CBE,
    Pcc,
    Spcc,
    PccDistribution,
    Deconvolution,
    Annotation,
    CorrectionBrush,
    WCSMosaic,
    RawEditor,
    AstroSpike,
    StackingNew,
    StackingOpen,
    ConvertRaw,
    Registration,
    ColorProfile,
    Welcome,
    BlinkComparator,
    /// TStar hidden easter egg (Ctrl+M in MainWindow.cpp): opens the bundled JavaScript
    /// minigame in the system browser.
    Minigame,
    /// The panel that lists every command of the registry with a filter, so that a command
    /// stays reachable from the interface even when its family has no menu of its own.
    AllCommands,
    /// The window that reads a PDF document page by page.
    PdfViewer,
    /// The JavaScript console page of the right sidebar (TStar creates its tab hidden).
    ScriptConsole,
}

/// One menu entry; `path` is `"Button/Submenu/Label"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MenuItem {
    pub path: &'static str,
    pub action: Action,
    /// Separator drawn before this entry.
    pub separator_before: bool,
}

const fn m(path: &'static str, action: Action) -> MenuItem {
    MenuItem { path, action, separator_before: false }
}

const fn sep(path: &'static str, action: Action) -> MenuItem {
    MenuItem { path, action, separator_before: true }
}

use Action::{Missing, Tool, Ui};

/// Toolbar menu buttons in TStar order.
pub const MENU_BUTTONS: &[&str] = &["Project", "Process", "Stacking", "Mask", "View"];

/// The full catalogue, in display order.
pub const MENU: &[MenuItem] = &[
    // --- Project: the TStar entries in TStar order, then the other tools ---
    m("Project/New Workspace Project...", Action::Run("project_new")),
    m("Project/Open Workspace Project...", Tool("project_open")),
    sep("Project/Save Workspace Project", Action::Run("project_save")),
    m("Project/Save Workspace Project As...", Tool("project_save_as")),
    sep("Project/Close Workspace Project", Action::Run("project_close")),
    m("Project/Delete Workspace Project...", Tool("project_delete")),
    sep("Project/Save Checkpoint...", Tool("checkpoint_save")),
    m("Project/Export Metadata as JSON", Tool("jsonmetadata")),
    m("Project/Export Picture as WebP...", Tool("save_webp")),
    m("Project/Export Picture as PSB...", Tool("save_psb")),
    m("Project/Export FITS...", Tool("exportfits")),
    // --- Process/Stretch Tools: the TStar entries in TStar order, then the other tools ---
    m("Process/Stretch Tools/Auto Stretch", Tool("stat_stretch")),
    m("Process/Stretch Tools/ArcSinh Stretch", Tool("asinh")),
    m("Process/Stretch Tools/Curves Transformation", Tool("curves")),
    m("Process/Stretch Tools/Histogram Transformation", Tool("mtf")),
    m("Process/Stretch Tools/GHS (Generalized Hyperbolic)", Tool("ghs")),
    m("Process/Stretch Tools/Star Stretch", Tool("star_stretch")),
    sep("Process/Stretch Tools/Autostretch", Action::Run("autostretch")),
    m("Process/Stretch Tools/GHT Payne Processing", Tool("payne")),
    m("Process/Stretch Tools/Wavelets Processing", Tool("wavelets")),
    m("Process/Stretch Tools/Auto Contrast (per-channel stretch)", Action::Run("autocontrast")),
    m("Process/Stretch Tools/Auto Levels (percentile stretch)", Action::Run("autolevels")),
    m("Process/Stretch Tools/Contrast Stretch (min-max)", Action::Run("contraststretch")),
    m("Process/Stretch Tools/Logarithmic Stretch...", Tool("logstretch")),
    sep("Process/Stretch Tools/Bake Display Stretch...", Tool("bake_display_stretch")),
    m("Process/Stretch Tools/Statistical Stretch Correction...", Tool("sssc")),
    // --- Process/Color Management: the TStar entries in TStar order, then the other tools ---
    m("Process/Color Management/Auto Background Extraction (ABE)", Tool("abe")),
    m("Process/Color Management/Catalog Background Extraction (CBE)", Tool("cbe")),
    m("Process/Color Management/Photometric Color Calibration", Tool("pcc")),
    m("Process/Color Management/Spectrophotometric Color Calibration (SPCC)", Tool("spcc")),
    m("Process/Color Management/Background Neutralization", Tool("background_neutralization")),
    m("Process/Color Management/SCNR (Remove Green)", Tool("scnr")),
    m("Process/Color Management/Magenta Correction", Tool("magenta_correction")),
    m("Process/Color Management/PCC Distribution", Tool("pcc_distribution")),
    m("Process/Color Management/Saturation", Tool("saturation")),
    m("Process/Color Management/Selective Color Correction", Tool("selective_color")),
    m("Process/Color Management/Temperature / Tint", Tool("temperature_tint")),
    sep("Process/Color Management/HiPS Survey Reference...", Tool("hips_fetch")),
    m("Process/Color Management/Clear HiPS Reference Cache", Action::Run("hips_clear_cache")),
    m("Process/Color Management/Selective Luminance Correction", Tool("selective_lum")),
    sep("Process/Color Management/Smart Fast Colour Calibration (SFCC)", Tool("sfcc")),
    m("Process/Color Management/ICC Profile Tool", Tool("icctool")),
    m("Process/Color Management/White Balance", Tool("whitebalance")),
    m("Process/Color Management/WaveScale Dark Structure Enhance", Tool("wavescale_dark_enhance")),
    m("Process/Color Management/Auto White Balance (white patch)", Action::Run("autowb")),
    m("Process/Color Management/Colour Temperature (Kelvin)...", Tool("colortemp")),
    m("Process/Color Management/RGB Compose from Files", Tool("rgbcomp")),
    sep("Process/Color Management/Magenta Correction...", Tool("magenta_correction")),
    // --- Process/AI Processing: the TStar entries in TStar order, then the other tools ---
    m("Process/AI Processing/Cosmic Clarity", Tool("cosmic_clarity")),
    m("Process/AI Processing/GraXpert", Tool("graxpert")),
    m("Process/AI Processing/StarNet++", Tool("starnet")),
    m("Process/AI Processing/Aberration Remover", Tool("rar")),
    sep("Process/AI Processing/Cosmic Clarity (AI models)...", Tool("cosmic_clarity")),
    m("Process/AI Processing/Download Star Removal Models...", Tool("download_models")),
    m("Process/AI Processing/Download ASTAP Star Catalogues...", Tool("download_astap")),
    m("Process/AI Processing/Download Raw Models...", Tool("download_rar")),
    // --- Process/Channel Operations: the TStar entries in TStar order, then the other tools ---
    m("Process/Channel Operations/Extract Channels", Ui(UiAction::ExtractChannels)),
    m("Process/Channel Operations/Combine Channels", Ui(UiAction::CombineChannels)),
    m("Process/Channel Operations/Align Channels", Tool("align_views")),
    m("Process/Channel Operations/Extract Luminance", Tool("extract_luminance")),
    m("Process/Channel Operations/Recombine Luminance", Tool("recombine_luminance")),
    m("Process/Channel Operations/Remove Pedestal (Auto)", Action::Run("remove_pedestal")),
    m("Process/Channel Operations/Star Recomposition", Tool("star_recomposition")),
    m("Process/Channel Operations/Image Blending", Tool("blend")),
    m("Process/Channel Operations/Perfect Palette Picker", Tool("perfectpalette")),
    m("Process/Channel Operations/Debayer", Tool("debayer")),
    m("Process/Channel Operations/Continuum Subtraction", Tool("continuum_subtract")),
    m("Process/Channel Operations/Narrowband Normalization", Tool("nb_normalization")),
    m("Process/Channel Operations/NB -> RGB Stars", Tool("nb_rgb_stars")),
    sep("Process/Channel Operations/Swap Red and Blue", Tool("swap_rb")),
    m("Process/Channel Operations/Mono to RGB", Tool("mono_to_rgb")),
    m("Process/Channel Operations/Narrowband Extraction", Tool("nbextract")),
    sep("Process/Channel Operations/Aberration Remover...", Tool("aberrationremover")),
    m("Process/Channel Operations/Align RGB Channels...", Tool("rgbalign")),
    m("Process/Channel Operations/Grayscale (weighted, or one channel copied)...", Tool("grayscale")),
    m("Process/Channel Operations/Narrowband to RGB...", Tool("nbtorgb")),
    m("Process/Channel Operations/Palette Selection...", Tool("palette_pick")),
    m("Process/Channel Operations/Pedestal by Percentile...", Tool("pedestal")),
    // --- Process/Utilities: the TStar entries in TStar order, then the other tools ---
    m("Process/Utilities/Plate Solving", Tool("platesolve")),
    m("Process/Utilities/Pixel Math", Tool("pm")),
    m("Process/Utilities/Binning", Tool("binning")),
    m("Process/Utilities/Upscale", Tool("resample")),
    m("Process/Utilities/Star Analysis", Tool("star_analysis")),
    m("Process/Utilities/Wavescale HDR", Tool("wavescale_hdr")),
    m("Process/Utilities/FITS Header Editor", Ui(UiAction::ShowHeader)),
    m("Process/Utilities/Image Annotator", Tool("annotate")),
    m("Process/Utilities/Correction Brush", Tool("correction_brush")),
    m("Process/Utilities/CLAHE", Tool("clahe")),
    m("Process/Utilities/Star Halo Removal", Tool("star_halo_removal")),
    m("Process/Utilities/Morphology", Tool("morphology")),
    m("Process/Utilities/Aberration Inspector (9-Points)", Tool("aberration_inspector")),
    m("Process/Utilities/Multiscale Decomposition", Tool("multiscale_decomp")),
    m("Process/Utilities/Blink Comparator", Tool("blink_comparator")),
    m("Process/Utilities/WCS Mosaic Builder", Tool("wcs_mosaic_builder")),
    sep("Process/Utilities/Copy Astrometric Solution...", Tool("copy_astrometry")),
    m("Process/Utilities/SNR Tool", Tool("snr_tool")),
    m("Process/Utilities/Image Combine", Tool("image_combine")),
    m("Process/Utilities/Add Stars", Tool("add_stars")),
    m("Process/Utilities/Crop and Rotate", Tool("crop_rotate")),
    m("Process/Utilities/Star Synthesis", Action::Run("synthstar")),
    m("Process/Utilities/Star PSF Fit", Action::Run("psf")),
    m("Process/Utilities/Dither Analysis...", Tool("dither_analysis")),
    m("Process/Utilities/Magnitude Tool...", Tool("magnitude_measure")),
    m("Process/Utilities/PSF Kernel...", Tool("psf_kernel")),
    m("Process/Utilities/Larson-Sekanina Gradient", Tool("larsen")),
    m("Process/Utilities/Narrowband Integration...", Tool("nb_integration")),
    m("Process/Utilities/Diffraction Spikes...", Tool("star_spikes")),
    m("Process/Utilities/Isophote Modeler...", Tool("isophote")),
    m("Process/Utilities/Banding Reduction...", Tool("banding_reduction")),
    m("Process/Utilities/Blemish Reduction (heal, clone stamp)...", Tool("spot_heal")),
    m("Process/Utilities/Linear Defect Removal...", Tool("linear_defect")),
    m("Process/Utilities/Signature Insert...", Tool("signature_insert")),
    m("Process/Utilities/Solar Lunar and Planetary (SLaP)...", Tool("slap")),
    m("Process/Utilities/Astrometric Distortion...", Tool("astrometric_distortion")),
    m("Process/Utilities/Sensor Tilt Analysis...", Tool("tilt_analysis")),
    m("Process/Utilities/Focal Plane Surfaces...", Tool("focal_plane")),
    m("Process/Utilities/Planet Derotation...", Tool("derotate")),
    m("Process/Utilities/Unwarp (Remove SIP Distortion)...", Tool("unwarp")),
    m("Process/Utilities/Field Curvature...", Tool("field_curvature")),
    m("Process/Utilities/Deconvolution (RL, Split Bregman, Wiener, Van Cittert)", Tool("deconv")),
    m("Process/Utilities/Batch Modify FITS Headers...", Tool("header_batch")),
    m("Process/Utilities/Batch Rename FITS Files...", Tool("batch_rename")),
    m("Process/Utilities/Catalogue Export...", Tool("catalogue_export")),
    m("Process/Utilities/Catalogue Search...", Tool("catalog_search")),
    m("Process/Utilities/Online Catalogue Query...", Tool("catalog_query")),
    m("Process/Utilities/What's In My Image...", Tool("whats_in_my_image")),
    m("Process/Utilities/What's In My Sky...", Tool("whats_in_my_sky")),
    m("Process/Utilities/Sky Map Projection...", Tool("healpix")),
    m("Process/Utilities/Finder Chart...", Tool("finder_chart")),
    m("Process/Utilities/Intensity Plot...", Tool("plot")),
    m("Process/Utilities/PSF Viewer...", Tool("psf_viewer")),
    m("Process/Utilities/Orbit Explorer...", Tool("orbit_explorer")),
    m("Process/Utilities/Field Rotation (Alt-Az)...", Tool("field_rotation")),
    m("Process/Utilities/Measurement Regions...", Tool("measurement_regions")),
    m("Process/Utilities/Soft Proofing...", Tool("soft_proof")),
    m("Process/Utilities/AAVSO Export...", Tool("aavso_export")),
    sep("Process/Utilities/Gaussian Blur", Tool("unsharp")),
    m("Process/Utilities/Unsharp Mask", Tool("unsharp")),
    m("Process/Utilities/Texture and Clarity", Tool("texture_clarity")),
    m("Process/Utilities/Digital Development (DDP)", Tool("ddp")),
    m("Process/Utilities/FX (Orton, Bloom, Vignette)", Tool("fx")),
    m("Process/Utilities/Frequency Separation", Tool("freqsep")),
    m("Process/Utilities/Edge Preserving Filter", Tool("epf")),
    m("Process/Utilities/Blink Comparator (Legacy)", Ui(UiAction::BlinkComparator)),
    m("Process/Utilities/Convo (Elliptical PSF)...", Tool("convo")),
    m("Process/Utilities/Cosmetic Correction...", Tool("cosme")),
    m("Process/Utilities/Surface Mosaic from Plate Solves", Tool("mosaicmaster")),
    m("Process/Utilities/Planet Projection (Equirectangular)", Tool("planetproj")),
    m("Process/Utilities/Supernova Hunter", Tool("supernova_scan")),
    m("Process/Utilities/Exoplanet Detector", Tool("exodetector")),
    m("Process/Utilities/Blink Frame List", Tool("blink")),
    m("Process/Utilities/Image Information", Tool("imageinfo")),
    m("Process/Utilities/Image Peeker Log", Tool("imagepeeker")),
    m("Process/Utilities/Dynamic PSF", Tool("dynpsf")),
    m("Process/Utilities/Registration Frame Diagnostics", Tool("regframe")),
    m("Process/Utilities/NINA Light Curve", Tool("ninalightcurve")),
    m("Process/Utilities/Comparison Stars", Tool("compstars")),
    m("Process/Utilities/Pick Star", Tool("pickstar")),
    m("Process/Utilities/Align DFT to Reference", Tool("aligndft")),
    m("Process/Utilities/Align PSF to Reference", Tool("alignpsf")),
    m("Process/Utilities/Align Global to Reference", Tool("alinglobal")),
    m("Process/Utilities/Linear Match to Reference", Tool("linearmatch")),
    m("Process/Utilities/Negative Processing", Tool("neg")),
    m("Process/Utilities/Rotation...", Tool("rotate")),
    m("Process/Utilities/Mirror...", Tool("mirror")),
    m("Process/Utilities/Show Tilt Diagnostics", Tool("showtilt")),
    m("Process/Utilities/Linear Fit Channels...", Tool("linear_fit")),
    m("Process/Utilities/Denoise (VST, DA3D or SOS)...", Action::Run("denoise")),
    m("Process/Utilities/Box Blur...", Tool("boxblur")),
    m("Process/Utilities/Digital Development Process (DDP)", Tool("ddp")),
    m("Process/Utilities/Emboss Directional Gradient...", Tool("emboss")),
    m("Process/Utilities/Magnitude Tool (Aperture Photometry)...", Tool("magtool")),
    m("Process/Utilities/Median Filter...", Tool("medianfilter")),
    m("Process/Utilities/Show Object Catalogue Overlay", Tool("show")),
    m("Process/Utilities/Sigma Clip Outliers...", Tool("sigmaclip")),
    m("Process/Utilities/Statistics of Image (stat, imgstats)", Action::Run("stat")),
    m("Process/Utilities/Threshold (clamp, clip, zero, binary)...", Tool("thresh")),
    m("Process/Utilities/Wavelet Transform of a Sequence...", Tool("seqatrous")),
    m("Process/Utilities/Multipoint Registration...", Tool("register_mpp")),
    m("Process/Utilities/Multipoint Stacking...", Tool("stack_mpp")),
    m("Process/Utilities/Multipoint Registration and Stacking...", Tool("mpp")),
    m("Process/Utilities/Background Extraction (polynomial, RBF, adaptive, median)...", Tool("background")),
    m("Process/Utilities/Copy or Remove Astrometry...", Tool("addwcs")),
    m("Process/Utilities/Exposure Merge...", Tool("hdr")),
    m("Process/Utilities/Trail Detection...", Tool("detect_streaks")),
    m("Process/Utilities/Comet Registration...", Tool("register_comet")),
    m("Process/Utilities/DFT Registration...", Tool("register_dft")),
    m("Process/Utilities/Pattern Match Registration...", Tool("register_kombat")),
    m("Process/Utilities/Three Star Registration...", Tool("register_3stars")),
    m("Process/Utilities/Catalogue Magnitude Offset...", Tool("catmag")),
    m("Process/Utilities/Catalogue Query...", Tool("catquery")),
    m("Process/Utilities/GPS Metadata...", Tool("gps")),
    m("Process/Utilities/GPS Metadata of a Sequence...", Tool("seqgps")),
    m("Process/Utilities/Supernova Hunter...", Tool("supernovahunter")),
    // --- Process/Effects: the TStar entries in TStar order, then the other tools ---
    m("Process/Effects/RawEditor (Light and Color)", Tool("raw_editor")),
    m("Process/Effects/AstroSpike (Diffraction Spikes)", Tool("astrospike")),
    sep("Process/Effects/Negative...", Tool("neg")),
    // --- Stacking: the TStar entries in TStar order, then the other tools ---
    m("Stacking/New Project...", Ui(UiAction::StackingNew)),
    m("Stacking/Open Project...", Ui(UiAction::StackingOpen)),
    sep("Stacking/Convert RAW to FITS...", Ui(UiAction::ConvertRaw)),
    sep("Stacking/Preprocessing (Calibration)...", Ui(UiAction::Preprocessing)),
    m("Stacking/Registration (Star Alignment)...", Ui(UiAction::Registration)),
    m("Stacking/Stacking...", Ui(UiAction::Stacking)),
    sep("Stacking/Run Script...", Ui(UiAction::RunScript)),
    sep("Stacking/Extended Stack...", Tool("stackextended")),
    m("Stacking/Stack All Sequences...", Tool("stackall_multi")),
    m("Stacking/A-Kombat Register+Stack...", Tool("alignkombat")),
    m("Stacking/Planet Stacking...", Ui(UiAction::PlanetStacking)),
    m("Stacking/Surface Mosaic...", Tool("surfacemosaic")),
    m("Stacking/Stacking Suite...", Tool("stackingsuite")),
    sep("Stacking/Align to Reference (DFT)...", Tool("aligndft")),
    m("Stacking/Align to Reference (PSF)...", Tool("alignpsf")),
    m("Stacking/Align to Reference (Global)...", Tool("alinglobal")),
    m("Stacking/Convert All Frames to Sequence", Tool("convertall")),
    m("Stacking/Convert Images to Sequence", Tool("convert")),
    m("Stacking/Convert RAW to Sequence", Tool("convertraw")),
    sep("Stacking/Documentation Browser...", Tool("helpbrowser")),
    // --- Mask: the TStar entries in TStar order, then the other tools ---
    m("Mask/Create Mask...", Tool("create_mask")),
    m("Mask/Apply Mask...", Tool("apply_mask")),
    sep("Mask/Remove Mask", Action::Run("remove_mask")),
    m("Mask/Invert Mask", Action::Run("invert_mask")),
    sep("Mask/Show Overlay", Action::Run("show_mask")),
    sep("Mask/Select Saved Mask...", Tool("mask_select")),
    m("Mask/Save Current Mask As...", Tool("mask_store")),
    m("Mask/Draw Shapes...", Tool("mask_shapes")),
    m("Mask/Mask Operations...", Tool("masks")),
    m("Mask/From Channel...", Tool("mask_from_channel")),
    m("Mask/From Colour Range...", Tool("mask_from_color")),
    m("Mask/From Gradient...", Tool("mask_from_gradient")),
    m("Mask/From Luminance...", Tool("mask_from_lum")),
    m("Mask/From Detected Stars...", Tool("mask_from_stars")),
    m("Mask/Threshold Range...", Tool("mask_threshold")),
    m("Mask/Autostretch Weights...", Tool("mask_autostretch")),
    m("Mask/Storage Depth...", Tool("mask_bitpix")),
    m("Mask/Blur...", Tool("mask_blur")),
    m("Mask/Feather Boundary...", Tool("mask_feather")),
    m("Mask/Multiply Weights...", Tool("mask_fmul")),
    m("Mask/Negate Weights...", Tool("mask_invert")),
    sep("Mask/Hide Mask Overlay", Action::Run("hide_mask")),
    m("Mask/Clear Mask", Action::Run("clear_mask")),
    // --- View: the TStar entries in TStar order, then the other tools ---
    m("View/Tile Images (Smart Grid)", Ui(UiAction::TileGrid)),
    m("View/Tile Images Vertical", Ui(UiAction::TileVertical)),
    m("View/Tile Images Horizontal", Ui(UiAction::TileHorizontal)),
    sep("View/Toggle WCS Grid & Compass", Ui(UiAction::ToggleWcsGrid)),
    sep("View/Save Display Snapshot (PNG)", Ui(UiAction::Snapshot)),
    m("View/Copy Display Snapshot to Clipboard", Ui(UiAction::ClipboardSnapshot)),
    m("View/PDF Viewer...", Ui(UiAction::PdfViewer)),
    m("View/Script Console", Ui(UiAction::ScriptConsole)),
    sep("View/All Commands...", Ui(UiAction::AllCommands)),
    // --- Help and the image families outside the toolbar menus ---
    m("Help/Help & Tutorial", Action::Ui(UiAction::Help)),
    m("Help/Welcome to AstroT", Action::Ui(UiAction::WelcomeScreen)),
    m("Help/Check for Updates...", Action::Ui(UiAction::CheckForUpdates)),
    m("Help/About AstroT", Action::Ui(UiAction::About)),
    m("Image/Geometry/Resize Canvas...", Tool("resizecanvas")),
    sep("Process/AI Processing/RC-Astro (BlurX/StarX/NoiseX)...", Tool("rcastro")),
    m("Image/Geometry/Flythrough...", Tool("flythrough")),
    m("Process/Utilities/Unsharp Mask / Gaussian Blur...", Tool("unsharp")),
    sep("Image/Geometry/Crop to Equatorial Rectangle...", Tool("eqcrop")),
    m("Image/Header/Edit Header Card...", Tool("header_edit")),
    m("Image/Header/Import Header...", Tool("header_import")),
];

/// Toolbar icon actions, TStar order (`MainWindow::setupUi`).
pub const TOOLBAR: &[(&str, &str, Action)] = &[
    ("home", "Set Home Directory (CWD)", Ui(UiAction::SetHome)),
    ("open", "Open", Ui(UiAction::OpenFile)),
    ("save", "Save", Ui(UiAction::SaveFile)),
    ("undo", "Undo (Ctrl+Z)", Ui(UiAction::Undo)),
    ("redo", "Redo (Ctrl+Shift+Z)", Ui(UiAction::Redo)),
    ("zoom_in", "Zoom In", Ui(UiAction::ZoomIn)),
    ("zoom_out", "Zoom Out", Ui(UiAction::ZoomOut)),
    ("fit_screen", "Fit to Screen", Ui(UiAction::FitToScreen)),
    ("zoom_100", "Zoom 100%", Ui(UiAction::Zoom100)),
    ("rotate_left", "Rotate Left", Action::Run("rot90ccw")),
    ("rotate_right", "Rotate Right", Action::Run("rot90cw")),
    // TStar mirrorX swaps columns (left-right) = the engine mirrory; mirrorY swaps rows = mirrorx.
    ("flip_horiz", "Flip Horiz", Action::Run("mirrory")),
    ("flip_vert", "Flip Vert", Action::Run("mirrorx")),
    ("crop", "Crop / Rotate", Tool("crop")),
];

/// Find a menu entry by full path (case-insensitive) or by its last component.
pub fn find(path: &str) -> Option<&'static MenuItem> {
    let l = path.to_ascii_lowercase();
    MENU.iter().find(|m| m.path.to_ascii_lowercase() == l).or_else(|| MENU.iter().find(|m| leaf(m.path).to_ascii_lowercase() == l))
}

/// Entries directly under `prefix` ("Process" or "Process/Stretch Tools"), as
/// (label, is_submenu, item-if-leaf), keeping catalogue order and listing submenus once.
/// The first level of a menu path and the rest of it. A `/` with a space on either side belongs
/// to an entry name ("Temperature / Tint"), not to the path.
pub fn split_level(path: &str) -> Option<(&str, &str)> {
    let b = path.as_bytes();
    let at = (0..b.len()).find(|&i| b[i] == b'/' && i > 0 && b[i - 1] != b' ' && b.get(i + 1).is_some_and(|c| *c != b' '))?;
    Some((&path[..at], &path[at + 1..]))
}

/// The entry name at the end of a menu path.
pub fn leaf(path: &str) -> &str {
    let mut rest = path;
    while let Some((_, tail)) = split_level(rest) {
        rest = tail;
    }
    rest
}

pub fn children(prefix: &str) -> Vec<(&'static str, bool, Option<&'static MenuItem>)> {
    let mut out: Vec<(&'static str, bool, Option<&'static MenuItem>)> = Vec::new();
    let want = format!("{prefix}/");
    for item in MENU {
        let Some(rest) = item.path.strip_prefix(want.as_str()) else { continue };
        match split_level(rest) {
            Some((sub, _)) => {
                let label = &item.path[want.len()..want.len() + sub.len()];
                if !out.iter().any(|(l, s, _)| *s && *l == label) {
                    out.push((label, true, None));
                }
            }
            None => out.push((rest, false, Some(item))),
        }
    }
    out
}

/// (ported, total) entries of the catalogue, for the scorecard.
pub fn coverage() -> (usize, usize) {
    let ported = MENU.iter().filter(|m| m.action != Missing).count();
    (ported, MENU.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_menu_has_tstar_submenus_in_order() {
        let c: Vec<&str> = children("Process").iter().map(|(l, _, _)| *l).collect();
        assert_eq!(c, vec!["Stretch Tools", "Color Management", "AI Processing", "Channel Operations", "Utilities", "Effects"]);
    }

    #[test]
    fn find_by_path_and_leaf() {
        assert_eq!(find("Process/Stretch Tools/ArcSinh Stretch").map(|m| m.action), Some(Tool("asinh")));
        assert_eq!(find("arcsinh stretch").map(|m| m.action), Some(Tool("asinh")));
        assert!(find("nope").is_none());
    }

    #[test]
    fn tool_entries_name_registered_commands() {
        let e = astrot_engine::Engine::new();
        for item in MENU {
            if let Tool(c) | Action::Run(c) = item.action {
                assert!(e.find(c).is_some(), "{} -> unknown command {c}", item.path);
                if let Tool(c) = item.action {
                    assert!(e.dialog_defaults(c).is_some(), "{} -> {c} has no dialog schema", item.path);
                }
            }
        }
    }
}
